//! Application-owned duplication and reusable assets preserve local identities.

use ct_app::asset_library::{AssetKind, selection};
use ct_app::{duplication, scoped_editor::ScopedEditor};
use ct_model::annotation::AudioVisualizerSource as Source;
use ct_model::{Annotation, Clip, ClipId, ClipSource, Project, Time, Timeline};

fn s(seconds: i64) -> Time {
    Time::from_seconds(seconds as f64)
}

fn fixture(block_copy: bool) -> (Project, ClipId, ClipId) {
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(3);
    let audio = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                s(1),
                ClipSource::Color([20, 40, 60, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut annotation = Annotation::audio_level_bars();
    annotation.audio_source = Source::TrackPreMaster(project.timeline.tracks[0].id);
    let view = project
        .timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                s(1),
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    if block_copy {
        project
            .timeline
            .insert_clip(
                1,
                Clip::new(s(1), s(1), ClipSource::Color([255; 4]), Time::ZERO, None),
            )
            .unwrap();
    }
    (project, audio, view)
}

fn source(timeline: &Timeline, id: ClipId) -> Source {
    match &timeline.clip(id).unwrap().source {
        ClipSource::Annotation(annotation) => annotation.audio_source,
        _ => panic!("expected visualizer"),
    }
}

fn child(project: &Project, id: ClipId) -> &Timeline {
    match &project.timeline.clip(id).unwrap().source {
        ClipSource::Group(group) => &group.timeline,
        _ => panic!("expected composition"),
    }
}

#[test]
fn immediate_duplicate_preserves_external_source_in_both_placement_paths_with_one_undo() {
    for block_copy in [false, true] {
        let (project, _, view) = fixture(block_copy);
        let source_id = project.timeline.tracks[0].id;
        let original_track_count = project.timeline.tracks.len();
        let clipboard = project.timeline.copy_clips(&[view]);
        assert!(!clipboard.preserve_external_audio_sources);
        let saved_clipboard = clipboard.clone();
        let mut editor = ScopedEditor::new(project.clone());
        let ids = editor
            .apply_edit("Duplicate", |project| {
                duplication::duplicate(project, &[view])
            })
            .unwrap();
        let after = editor.project();
        assert_eq!(
            source(&after.timeline, ids[0]),
            Source::TrackPreMaster(source_id)
        );
        assert_eq!(
            after.timeline.find(ids[0]).unwrap().track,
            if block_copy { original_track_count } else { 1 }
        );
        assert_eq!(after.timeline.clip(view), project.timeline.clip(view));
        assert_eq!(
            clipboard, saved_clipboard,
            "duplicate never changes the persistent clipboard"
        );
        after.timeline.validate().unwrap();
        let after = after.clone();
        assert!(editor.undo());
        assert_eq!(editor.root_project(), &project);
        assert!(!editor.can_undo());
        assert!(editor.redo());
        assert_eq!(editor.root_project(), &after);
    }
}

#[test]
fn duplicate_copied_dependency_follows_fresh_tracks_without_modifying_originals() {
    for block_copy in [false, true] {
        let (mut project, audio, view) = fixture(block_copy);
        let before = project.clone();
        let ids = duplication::duplicate(&mut project, &[view, audio]).unwrap();
        let copied_source_track = project.timeline.find(ids[0]).unwrap().track;
        assert_eq!(
            source(&project.timeline, ids[1]),
            Source::TrackPreMaster(project.timeline.tracks[copied_source_track].id)
        );
        assert_eq!(
            copied_source_track,
            if block_copy {
                before.timeline.tracks.len()
            } else {
                0
            }
        );
        for original in before.timeline.tracks.iter().flat_map(|track| &track.clips) {
            assert_eq!(project.timeline.clip(original.id), Some(original));
        }
        project.timeline.validate().unwrap();
    }
}

#[test]
fn library_composition_instances_keep_internal_sources_and_external_selection_becomes_unbound() {
    let (project, audio, view) = fixture(false);
    let complete = selection::capture(&project, &[audio, view], AssetKind::Composition).unwrap();
    let external = selection::capture(&project, &[view], AssetKind::Composition).unwrap();
    assert_eq!(source(&external.timeline, view), Source::Unbound);
    assert_eq!(
        source(&complete.timeline, view),
        Source::TrackPreMaster(complete.timeline.tracks[0].id)
    );
    assert_eq!(
        selection::capture(&project, &[], AssetKind::Template).unwrap(),
        project
    );

    let mut destination = Project::default();
    let first = selection::insert(&mut destination, &complete, "First", 0, Time::ZERO).unwrap();
    let second = selection::insert(&mut destination, &complete, "Second", 0, s(2)).unwrap();
    for id in [first, second] {
        let timeline = child(&destination, id);
        let view = timeline.tracks[1].clips[0].id;
        assert_eq!(
            source(timeline, view),
            Source::TrackPreMaster(timeline.tracks[0].id)
        );
        timeline.validate().unwrap();
    }
    let before_second = child(&destination, second).clone();
    let place = destination.timeline.find(first).unwrap();
    let ClipSource::Group(group) =
        &mut destination.timeline.tracks[place.track].clips[place.index].source
    else {
        panic!("group")
    };
    group.timeline.remove_track(0).unwrap();
    let view = group.timeline.tracks[0].clips[0].id;
    assert_eq!(source(&group.timeline, view), Source::Unbound);
    assert_eq!(child(&destination, second), &before_second);
    destination.timeline.validate().unwrap();
}

#[test]
fn effects_capture_drops_binding_and_apply_leaves_destination_annotation_binding_intact() {
    let (mut project, _, view) = fixture(false);
    let original = source(&project.timeline, view);
    let effect = selection::capture(&project, &[view], AssetKind::Effects).unwrap();
    assert!(!effect.uses_audio_source_bindings());
    assert!(matches!(
        effect.timeline.tracks[0].clips[0].source,
        ClipSource::Color(_)
    ));
    selection::apply_effects(&mut project, &effect, &[view]).unwrap();
    assert_eq!(source(&project.timeline, view), original);
    project.timeline.validate().unwrap();
}

#[path = "audio_binding_edits/package.rs"]
mod package;
