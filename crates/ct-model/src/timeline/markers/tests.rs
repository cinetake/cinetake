use super::*;
use crate::{Editor, FrameRate, Group, MediaId, Project, Speed};

fn s(value: f64) -> Time {
    Time::from_seconds(value)
}

fn fixture() -> (Timeline, ClipId) {
    let mut timeline = Timeline::with_tracks(2);
    let id = timeline
        .insert_clip(
            0,
            Clip::new(
                s(2.0),
                s(8.0),
                ClipSource::Media {
                    media: MediaId(1),
                    video_stream: Some(0),
                    audio_stream: Some(1),
                },
                s(3.0),
                Some(s(30.0)),
            ),
        )
        .unwrap();
    (timeline, id)
}

fn times(timeline: &Timeline) -> Vec<Time> {
    timeline
        .resolved_markers()
        .into_iter()
        .map(|m| m.time)
        .collect()
}

#[test]
fn clip_marker_clock_survives_move_trim_speed_split_and_copy() {
    let (mut timeline, id) = fixture();
    let marker = timeline
        .add_clip_marker(id, s(6.0), "Source seven")
        .unwrap();
    assert_eq!(timeline.clip(id).unwrap().markers[0].source_time, s(7.0));
    timeline.move_clips(&[id], s(1.0), 0).unwrap();
    assert_eq!(times(&timeline), [s(7.0)]);
    timeline.trim_start(id, s(8.0)).unwrap();
    assert!(times(&timeline).is_empty());
    timeline.trim_start(id, s(3.0)).unwrap();
    timeline
        .set_speed(&[id], Speed::from_factor(2.0), None)
        .unwrap();
    assert_eq!(times(&timeline), [s(5.0)]);
    let right = timeline.split(&[id], s(5.0)).unwrap()[0];
    assert_eq!(
        times(&timeline),
        [s(5.0)],
        "a boundary belongs only to the right half"
    );
    assert_eq!(timeline.clip(right).unwrap().markers[0].id, marker);
    let copied = timeline.copy_clips(&[right]);
    timeline.paste(&copied, s(12.0), 1).unwrap();
    assert_eq!(times(&timeline), [s(5.0), s(12.0)]);
    timeline.ripple_delete_clips(&[id]).unwrap();
    assert_eq!(times(&timeline), [s(3.0), s(12.0)]);
}

#[test]
fn nested_markers_use_parent_windows_and_exact_source_clocks() {
    let (mut child, id) = fixture();
    child.add_marker(s(2.0), "Local timeline");
    child.add_clip_marker(id, s(6.0), "Nested clip").unwrap();
    let mut root = Timeline::with_tracks(1);
    let mut wrapper = Clip::new(
        s(4.0),
        s(4.0),
        ClipSource::Group(Box::new(Group::new(child))),
        s(2.0),
        Some(s(10.0)),
    );
    wrapper.speed = Speed::from_factor(2.0);
    let group = root.insert_clip(0, wrapper).unwrap();
    root.add_clip_marker(group, s(7.0), "Wrapper").unwrap();
    assert_eq!(times(&root), [s(4.0), s(6.0), s(7.0)]);
    assert_eq!(root.resolved_markers()[1].address.path, [group]);
    let before = times(&root);
    root.ungroup_clip(group).unwrap();
    assert_eq!(times(&root), before);
}

#[test]
fn stills_repeat_a_matching_marker_once_per_visible_instance() {
    let (mut timeline, id) = fixture();
    timeline.add_clip_marker(id, s(6.0), "Freeze here").unwrap();
    let still = timeline.freeze_frame(s(6.0), s(2.0)).unwrap()[0];
    assert_eq!(times(&timeline), [s(6.0), s(8.0)]);
    assert_eq!(timeline.clip(still).unwrap().markers[0].source_time, s(7.0));
    timeline.set_still_length(still, s(3.0)).unwrap();
    assert_eq!(times(&timeline), [s(6.0), s(9.0)]);
    timeline
        .hold_frame(id, super::super::Edge::Start, s(1.0), FrameRate::FPS_30)
        .unwrap();
    assert_eq!(times(&timeline), [s(7.0), s(10.0)]);
}

#[test]
fn edits_validate_bounds_locks_and_history_atomically() {
    let (timeline, id) = fixture();
    let mut project = Project::default();
    project.timeline = timeline;
    let mut editor = Editor::new(project);
    let marker = editor
        .apply("Add marker", |p| {
            p.timeline.add_clip_marker(id, s(5.0), "Before")
        })
        .unwrap();
    editor
        .apply("Edit marker", |p| {
            p.timeline.set_clip_marker(id, marker, s(8.0), "After")
        })
        .unwrap();
    assert_eq!(
        editor.project().timeline.clip(id).unwrap().markers[0].label,
        "After"
    );
    editor.undo();
    assert_eq!(
        editor.project().timeline.clip(id).unwrap().markers[0].label,
        "Before"
    );
    editor.undo();
    assert!(!editor.project().timeline.has_clip_markers());
    editor.redo();
    let mut timeline = editor.project().timeline.clone();
    let before = timeline.clone();
    assert_eq!(
        timeline.set_clip_marker(id, marker, s(-1.0), "Bad"),
        Err(EditError::InvalidTime)
    );
    assert_eq!(
        timeline.set_clip_marker(id, marker, s(30.0), "Bad"),
        Err(EditError::InvalidTime)
    );
    assert_eq!(timeline, before);
    timeline.tracks[0].locked = true;
    assert_eq!(
        timeline.remove_clip_marker(id, marker),
        Err(EditError::Locked)
    );
    assert_eq!(
        timeline.add_clip_marker(id, s(5.0), "Bad"),
        Err(EditError::Locked)
    );
}

#[test]
fn optional_storage_and_marker_ids_survive_loading() {
    let (mut timeline, id) = fixture();
    let plain = serde_json::to_value(timeline.clip(id).unwrap()).unwrap();
    assert!(plain.get("markers").is_none());
    timeline
        .add_clip_marker(id, s(3.0), "Grüße Привет")
        .unwrap();
    let mut loaded: Timeline =
        serde_json::from_str(&serde_json::to_string(&timeline).unwrap()).unwrap();
    let next = loaded.add_clip_marker(id, s(4.0), "Next").unwrap();
    assert_ne!(loaded.clip(id).unwrap().markers[0].id, next);
    loaded.validate().unwrap();
    let audio = loaded.detach_audio(id).unwrap();
    assert!(loaded.clip(audio).unwrap().markers.is_empty());
    assert_eq!(loaded.resolved_markers().len(), 2);
}

#[test]
fn nested_clip_markers_alone_require_version_eight_and_round_trip() {
    let mut project = Project::default();
    let id = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                s(3.0),
                ClipSource::Color([0; 4]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    assert_eq!(project.required_version(), 1);
    let marker = project
        .timeline
        .add_clip_marker(id, s(1.0), "Portable marker")
        .unwrap();
    assert_eq!(project.required_version(), 8);
    let group = project.timeline.group_clips(&[id]).unwrap();
    assert_eq!(project.required_version(), 8);
    let json = project.to_json(None).unwrap();
    let restored = Project::from_json(&json, None).unwrap();
    assert_eq!(restored.timeline, project.timeline);
    project
        .timeline
        .at_path_mut(&[group])
        .unwrap()
        .remove_clip_marker(id, marker)
        .unwrap();
    assert_eq!(
        project.required_version(),
        4,
        "unused marker fields do not upgrade a group-only project"
    );
}

#[test]
fn range_speed_and_magnetic_packing_follow_attached_content() {
    let (mut timeline, id) = fixture();
    timeline.add_clip_marker(id, s(6.0), "Follow").unwrap();
    timeline.set_magnetic(0, true).unwrap();
    assert_eq!(times(&timeline), [s(4.0)]);
    timeline
        .speed_range(s(2.0), s(6.0), Speed::from_factor(2.0), None, None)
        .unwrap();
    assert_eq!(times(&timeline), [s(3.0)]);
    let targets = crate::snap::snap_targets(&timeline, &[], Time::ZERO);
    assert!(targets.contains(&s(3.0)));
    let marker_clip = timeline.resolved_markers()[0].address.clip.unwrap();
    assert!(!crate::snap::snap_targets(&timeline, &[marker_clip], Time::ZERO).contains(&s(3.0)));
}

#[test]
fn invalid_duplicate_marker_ids_are_rejected() {
    let (mut timeline, id) = fixture();
    timeline.add_clip_marker(id, s(4.0), "One").unwrap();
    let r = timeline.find(id).unwrap();
    let marker = timeline.tracks[r.track].clips[r.index].markers[0].clone();
    timeline.tracks[r.track].clips[r.index].markers.push(marker);
    assert!(timeline.validate().is_err());
}

#[test]
fn extending_an_unlimited_static_source_allows_markers_before_its_original_origin() {
    let mut timeline = Timeline::with_tracks(1);
    let id = timeline
        .insert_clip(
            0,
            Clip::new(s(3.0), s(3.0), ClipSource::Color([0; 4]), Time::ZERO, None),
        )
        .unwrap();
    timeline.trim_start(id, s(1.0)).unwrap();
    let marker = timeline
        .add_clip_marker(id, s(1.0), "Extended source")
        .unwrap();
    assert_eq!(timeline.clip(id).unwrap().markers[0].source_time, s(-2.0));
    timeline.validate().unwrap();
    timeline
        .set_clip_marker(id, marker, s(-1.0), "Moved")
        .unwrap();
    assert_eq!(times(&timeline), [s(2.0)]);
}

#[test]
fn ungrouping_a_retimed_static_source_preserves_its_marker_clock() {
    let mut child = Timeline::with_tracks(1);
    let id = child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                s(8.0),
                ClipSource::Color([0; 4]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    child.add_clip_marker(id, s(5.0), "Static source").unwrap();
    let mut wrapper = Clip::new(
        s(3.0),
        s(3.0),
        ClipSource::Group(Box::new(Group::new(child))),
        s(2.0),
        Some(s(8.0)),
    );
    wrapper.speed = Speed::from_factor(2.0);
    let mut timeline = Timeline::with_tracks(1);
    let group = timeline.insert_clip(0, wrapper).unwrap();
    let before = times(&timeline);
    assert_eq!(before, [s(4.5)]);
    timeline.ungroup_clip(group).unwrap();
    assert_eq!(times(&timeline), before);
}

#[test]
fn recursive_resolver_keeps_hidden_audio_metadata_and_clips_every_parent_window() {
    let (mut child, id) = fixture();
    child.add_clip_marker(id, s(3.0), "Outside trim").unwrap();
    child.add_clip_marker(id, s(6.0), "Inside").unwrap();
    child.add_marker(s(10.0), "Exclusive end");
    child.tracks[0].hidden = true;
    child.tracks[0].muted = true;
    let mut middle = Timeline::with_tracks(1);
    let mut inner = Clip::new(
        s(2.0),
        s(3.0),
        ClipSource::Group(Box::new(Group::new(child))),
        s(4.0),
        Some(s(10.0)),
    );
    inner.speed = Speed::from_factor(2.0);
    middle.insert_clip(0, inner).unwrap();
    let mut outer = Clip::new(
        s(1.0),
        s(6.0),
        ClipSource::Group(Box::new(Group::new(middle))),
        s(2.0),
        Some(s(5.0)),
    );
    outer.speed = Speed::from_factor(0.5);
    let mut timeline = Timeline::with_tracks(1);
    timeline.insert_clip(0, outer).unwrap();
    assert_eq!(times(&timeline), [s(3.0)]);
    assert_eq!(timeline.resolved_markers()[0].address.path.len(), 2);
}

#[test]
fn static_markers_follow_inserted_time_and_range_retiming() {
    let (mut timeline, video) = fixture();
    let annotation = timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                s(12.0),
                ClipSource::Color([0; 4]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    timeline
        .add_clip_marker(annotation, s(8.0), "Static point")
        .unwrap();
    timeline.freeze_frame(s(6.0), s(2.0)).unwrap();
    assert_eq!(times(&timeline), [s(10.0)]);
    timeline
        .speed_range(s(8.0), s(12.0), Speed::from_factor(2.0), None, None)
        .unwrap();
    assert_eq!(times(&timeline), [s(9.0)]);
    assert!(timeline.clip(video).is_some());
}
