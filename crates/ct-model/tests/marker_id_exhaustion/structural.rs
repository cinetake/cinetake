//! Additive source-only cases; run unchanged production before any repair.
use super::*;
use ct_model::annotation::AudioVisualizerSource;
use ct_model::matte::{Matte, MatteMode, MatteSource};
use ct_model::{Annotation, Track};

fn structural_values(timeline: &Timeline) -> BTreeSet<u64> {
    let mut values = BTreeSet::new();
    for track in &timeline.tracks {
        values.insert(track.id.0);
        for clip in &track.clips {
            values.insert(clip.id.0);
            values.extend(clip.link.map(|id| id.0));
            values.extend(clip.sync_group.map(|id| id.0));
            values.extend(clip.edit_link.map(|id| id.0));
            if let ClipSource::Group(group) = &clip.source {
                values.extend(structural_values(&group.timeline));
            }
        }
    }
    values.extend(timeline.markers.iter().map(|marker| marker.id.0));
    values
}

fn pending_then_insert(counter: u64, last_available: bool) {
    let mut project = Project::default();
    project
        .timeline
        .insert_clip(0, picture(0, [1, 2, 3, 255]))
        .unwrap();
    project.timeline.markers = vec![point(20, 4000, "existing")];
    let fixture = Loaded::new(project, Counter::Value(counter));
    let before = &fixture.project;
    let occupied = structural_values(&before.timeline);
    let mut editor = Editor::new(before.clone());
    let ids = editor
        .apply("Reserve then insert", |project| {
            let timeline = &mut project.timeline;
            let first = timeline.new_clip_id();
            if last_available {
                assert_eq!(
                    first.0,
                    u64::MAX,
                    "the last available increasing ID remains usable"
                );
            }
            let second = timeline.new_clip_id();
            let link = timeline.new_link_id();
            let sync = timeline.new_sync_group_id();
            let pending = [first.0, second.0, link.0, sync.0];
            assert_eq!(pending.into_iter().collect::<BTreeSet<_>>().len(), 4);
            assert!(
                pending
                    .into_iter()
                    .all(|id| id != 0 && !occupied.contains(&id))
            );
            // Nothing owned these four outputs in the model before this point.
            for (track, id) in [first, second].into_iter().enumerate() {
                let mut clip = picture(1000, [10 + track as u8, 20, 30, 255]);
                clip.id = id;
                clip.link = Some(link);
                clip.sync_group = Some(sync);
                assert_eq!(timeline.insert_clip(track, clip)?, id);
            }
            let marker = timeline.add_marker(ms(5000), "after pending values");
            assert!(!occupied.contains(&marker.0) && !pending.contains(&marker.0));
            Ok::<_, EditError>((first, second, marker))
        })
        .unwrap();
    let timeline = &editor.project().timeline;
    assert_eq!(
        timeline.clip(before.timeline.tracks[0].clips[0].id),
        Some(&before.timeline.tracks[0].clips[0])
    );
    assert_eq!(timeline.markers[0], before.timeline.markers[0]);
    let a = timeline.clip(ids.0).unwrap();
    let b = timeline.clip(ids.1).unwrap();
    assert_eq!(a.link, b.link);
    assert!(a.link.is_some());
    assert_eq!(a.sync_group, b.sync_group);
    assert!(a.sync_group.is_some());
    assert_eq!(timeline.markers[1].id, ids.2);
    one_undo(&mut editor, before);
    fixture.unchanged_file();
}

#[test]
fn persisted_max_counter_keeps_four_pending_outputs_distinct_before_insertion() {
    pending_then_insert(u64::MAX, false);
}

#[test]
fn final_available_max_id_and_later_pending_outputs_are_both_usable() {
    pending_then_insert(u64::MAX - 1, true);
}

#[test]
fn ordinary_pending_outputs_keep_existing_incrementing_order_control() {
    let mut timeline = Timeline::with_tracks(2);
    assert_eq!(timeline.new_clip_id().0, 3);
    assert_eq!(timeline.new_clip_id().0, 4);
    assert_eq!(timeline.new_link_id().0, 5);
    assert_eq!(timeline.new_sync_group_id().0, 6);
    assert_eq!(timeline.add_marker(ms(1000), "seven"), MarkerId(7));
}

fn reference_layer(nested: bool) -> Timeline {
    let mut timeline = Timeline::with_tracks(3);
    let a = timeline
        .insert_clip(0, picture(0, [70, 80, 90, 255]))
        .unwrap();
    let b = timeline
        .insert_clip(1, picture(0, [100, 110, 120, 255]))
        .unwrap();
    let mut annotation = Annotation::audio_spectrum();
    annotation.audio_source = AudioVisualizerSource::TrackPreMaster(timeline.tracks[0].id);
    let c = timeline
        .insert_clip(
            2,
            Clip::new(
                Time::ZERO,
                ms(1000),
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let link = timeline.new_link_id();
    let sync = timeline.new_sync_group_id();
    for track in &mut timeline.tracks[..2] {
        track.clips[0].link = Some(link);
        track.clips[0].sync_group = Some(sync);
    }
    timeline.link_clips(&[a, b, c]).unwrap();
    timeline.tracks[1].clips[0].effects.matte = Some(Matte {
        source: MatteSource::Track(timeline.tracks[0].id),
        mode: MatteMode::Luma,
    });
    timeline.tracks[0].clips[0].markers.push(ClipMarker {
        id: MarkerId(u64::MAX),
        source_time: ms(125),
        label: "local point unchanged".into(),
    });
    if nested {
        timeline.add_track(3);
        timeline
            .insert_clip(
                3,
                Clip::new(
                    Time::ZERO,
                    ms(1000),
                    ClipSource::Group(Box::new(Group::new(reference_layer(false)))),
                    Time::ZERO,
                    Some(ms(1000)),
                ),
            )
            .unwrap();
    }
    // Keep the source's ordinary counter low. Loaded marker metadata is what
    // forces the remapping path to cross the u64 boundary.
    timeline.markers = vec![
        point(u64::MAX, 250, "high layer point"),
        point(0, 750, "zero layer point"),
    ];
    timeline.validate().unwrap();
    timeline
}

#[test]
fn stale_nonzero_counters_do_not_reissue_existing_relationship_ids() {
    let mut timeline = reference_layer(false);
    timeline.markers.clear();
    let occupied = structural_values(&timeline);
    assert_eq!(timeline.tracks[0].clips[0].link.unwrap().0, 7);
    assert_eq!(timeline.tracks[0].clips[0].sync_group.unwrap().0, 8);
    assert_eq!(timeline.tracks[0].clips[0].edit_link.unwrap().0, 9);
    for stale in [6, 7, 8] {
        let mut project = Project::default();
        project.timeline = timeline.clone();
        let fixture = Loaded::new(project, Counter::Value(stale));
        let before = &fixture.project;
        let mut editor = Editor::new(before.clone());
        let fresh = editor
            .apply("Insert after stale relationship counter", |project| {
                let id = project.timeline.new_clip_id();
                assert!(
                    !occupied.contains(&id.0),
                    "fresh structural ID collided with an existing relationship"
                );
                let mut clip = picture(2000, [1, 1, 1, 255]);
                clip.id = id;
                assert_eq!(project.timeline.insert_clip(0, clip)?, id);
                Ok::<_, EditError>(id)
            })
            .unwrap();
        assert!(!occupied.contains(&fresh.0));
        for (actual, old) in editor
            .project()
            .timeline
            .tracks
            .iter()
            .zip(&before.timeline.tracks)
        {
            assert_eq!(&actual.clips[..1], &old.clips);
        }
        one_undo(&mut editor, before);
        fixture.unchanged_file();
    }
}

fn reference_project() -> (Loaded, ClipId) {
    let mut project = Project::default();
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                ms(1000),
                ms(1000),
                ClipSource::Group(Box::new(Group::new(reference_layer(true)))),
                Time::ZERO,
                Some(ms(1000)),
            ),
        )
        .unwrap();
    project
        .timeline
        .insert_clip(0, picture(2000, [11, 22, 33, 255]))
        .unwrap();
    project.timeline.markers = vec![point(0, 4000, "root zero"), point(1, 5000, "root one")];
    (Loaded::new(project, Counter::Preserve), group)
}

fn assert_reference_payloads(tracks: &[Track], markers: &[Marker], old: &Timeline, offset: Time) {
    assert_eq!(tracks.len(), old.tracks.len());
    assert_eq!(markers.len(), old.markers.len());
    assert_eq!(tracks[0].clips[0].link, tracks[1].clips[0].link);
    assert!(tracks[0].clips[0].link.is_some());
    assert_ne!(tracks[0].clips[0].link, old.tracks[0].clips[0].link);
    assert_eq!(tracks[0].clips[0].sync_group, tracks[1].clips[0].sync_group);
    assert!(tracks[0].clips[0].sync_group.is_some());
    assert_ne!(
        tracks[0].clips[0].sync_group,
        old.tracks[0].clips[0].sync_group
    );
    let edit = tracks[0].clips[0].edit_link;
    assert!(edit.is_some());
    assert_ne!(edit, old.tracks[0].clips[0].edit_link);
    assert_eq!(tracks[1].clips[0].edit_link, edit);
    assert_eq!(tracks[2].clips[0].edit_link, edit);
    assert_eq!(
        tracks[1].clips[0].effects.matte.unwrap().source,
        MatteSource::Track(tracks[0].id)
    );
    let ClipSource::Annotation(annotation) = &tracks[2].clips[0].source else {
        panic!("spectrum")
    };
    assert_eq!(
        annotation.audio_source,
        AudioVisualizerSource::TrackPreMaster(tracks[0].id)
    );
    for (i, (track, original)) in tracks.iter().zip(&old.tracks).enumerate() {
        assert_ne!(track.id, original.id);
        assert_eq!(track.clips.len(), 1);
        let actual = &track.clips[0];
        let mut expected = original.clips[0].clone();
        assert_ne!(actual.id, expected.id);
        expected.id = actual.id;
        expected.start += offset;
        if i < 2 {
            expected.link = tracks[0].clips[0].link;
            expected.sync_group = tracks[0].clips[0].sync_group;
        }
        if i < 3 {
            expected.edit_link = edit;
        }
        if i == 1 {
            expected.effects.matte.as_mut().unwrap().source = MatteSource::Track(tracks[0].id);
        }
        if let ClipSource::Annotation(value) = &mut expected.source {
            value.audio_source = AudioVisualizerSource::TrackPreMaster(tracks[0].id);
        }
        if let ClipSource::Group(expected_group) = &mut expected.source {
            let ClipSource::Group(actual_group) = &actual.source else {
                panic!("nested group")
            };
            assert_reference_payloads(
                &actual_group.timeline.tracks,
                &actual_group.timeline.markers,
                &expected_group.timeline,
                Time::ZERO,
            );
            // The recursively checked timeline is the only replaced payload;
            // canvas and all wrapper fields still compare exactly below.
            expected_group.timeline = actual_group.timeline.clone();
        }
        assert_eq!(actual, &expected);
        let mut expected_track = original.clone();
        expected_track.id = track.id;
        expected_track.clips = track.clips.clone();
        assert_eq!(track, &expected_track);
    }
    for (actual, original) in markers.iter().zip(&old.markers) {
        let mut expected = original.clone();
        expected.id = actual.id;
        expected.time += offset;
        assert_eq!(actual, &expected);
    }
}

#[test]
fn nested_high_marker_pastes_preserve_local_reference_maps_and_prior_instances() {
    let (fixture, group) = reference_project();
    let before = &fixture.project;
    let old = before.timeline.at_path(&[group]).unwrap();
    let copied = before.timeline.copy_clips(&[group]);
    let copied_before = copied.clone();
    let occupied = structural_values(&before.timeline);
    let mut editor = Editor::new(before.clone());
    let created = editor
        .apply("Paste reference-rich instances", |project| {
            let mut ids = project.timeline.paste(&copied, ms(6000), 0)?;
            ids.extend(project.timeline.paste(&copied, ms(8000), 0)?);
            Ok::<_, EditError>(ids)
        })
        .unwrap();
    assert_eq!(created.len(), 2);
    let mut issued = BTreeSet::new();
    for (index, id) in created.iter().enumerate() {
        assert!(!occupied.contains(&id.0) && issued.insert(id.0));
        let wrapper = editor.project().timeline.clip(*id).unwrap();
        assert_eq!(wrapper.start, ms(if index == 0 { 6000 } else { 8000 }));
        let child = editor.project().timeline.at_path(&[*id]).unwrap();
        assert_reference_payloads(&child.tracks, &child.markers, old, Time::ZERO);
        for fresh in structural_values(child) {
            assert!(
                !occupied.contains(&fresh) && issued.insert(fresh),
                "new instance reused a prior identity"
            );
        }
    }
    assert_eq!(
        &editor.project().timeline.tracks[0].clips[..2],
        &before.timeline.tracks[0].clips
    );
    assert_eq!(editor.project().timeline.markers, before.timeline.markers);
    assert_eq!(copied, copied_before);
    one_undo(&mut editor, before);
    fixture.unchanged_file();
}

#[test]
fn nested_high_marker_ungroup_preserves_literal_local_reference_maps() {
    let (fixture, group) = reference_project();
    let before = &fixture.project;
    let child = before.timeline.at_path(&[group]).unwrap();
    let occupied = structural_values(&before.timeline);
    let sibling = before.timeline.tracks[0].clips[1].clone();
    let mut editor = Editor::new(before.clone());
    let created = editor
        .apply("Ungroup reference-rich layer", |project| {
            project.timeline.ungroup_clip(group)
        })
        .unwrap();
    assert_eq!(created.len(), 4);
    assert!(created.iter().all(|id| !occupied.contains(&id.0)));
    let timeline = &editor.project().timeline;
    assert_reference_payloads(
        &timeline.tracks[..4],
        &timeline.markers[..2],
        child,
        ms(1000),
    );
    assert_eq!(&timeline.markers[2..], &before.timeline.markers);
    assert_eq!(timeline.clip(sibling.id), Some(&sibling));
    assert!(timeline.clip(group).is_none());
    one_undo(&mut editor, before);
    fixture.unchanged_file();
}

#[test]
fn issued_pending_identity_remains_reserved_in_a_clone_before_insertion() {
    let fixture = root_edges(Counter::Value(u64::MAX));
    let mut original = fixture.project.clone();
    let pending = original.timeline.new_clip_id();
    let original_after_reservation = original.clone();
    let mut fork = original.clone();
    let second = fork.timeline.new_clip_id();
    let third = fork.timeline.new_clip_id();
    assert_ne!(pending, second);
    assert_ne!(pending, third);
    assert_ne!(second, third);
    for (index, id) in [pending, second, third].into_iter().enumerate() {
        let mut clip = picture(index as i64 * 1000, [index as u8, 60, 70, 255]);
        clip.id = id;
        assert_eq!(fork.timeline.insert_clip(0, clip).unwrap(), id);
    }
    assert_eq!(original, original_after_reservation);
    assert_eq!(fork.timeline.markers, fixture.project.timeline.markers);
    identity_and_roundtrip(&fork);
    fixture.unchanged_file();
}

#[test]
fn failed_allocation_transaction_rolls_back_then_saved_insertions_remain_safe() {
    let fixture = root_edges(Counter::Value(u64::MAX));
    let before = &fixture.project;
    let mut editor = Editor::new(before.clone());
    let failed = editor.apply("Cancelled construction", |project| {
        let id = project.timeline.new_clip_id();
        let _unpublished_link = project.timeline.new_link_id();
        let mut clip = picture(0, [1, 2, 3, 255]);
        clip.id = id;
        assert_eq!(project.timeline.insert_clip(0, clip)?, id);
        Err::<(), _>(EditError::Nothing)
    });
    assert_eq!(failed, Err(EditError::Nothing));
    no_history(&editor, before);
    let first = editor
        .apply("Keep insertion", |project| {
            project.timeline.insert_clip(0, picture(0, [9, 8, 7, 255]))
        })
        .unwrap();
    assert!(!structural_values(&before.timeline).contains(&first.0));
    one_undo(&mut editor, before);
    // No pending external identity escapes the failed construction or survives
    // this disk boundary; only inserted model objects must retain ownership.
    let saved = Loaded::new(editor.project().clone(), Counter::Preserve);
    let saved_before = saved.project.clone();
    let mut reopened = Editor::new(saved_before.clone());
    let second = reopened
        .apply("Insert after reopen", |project| {
            project
                .timeline
                .insert_clip(0, picture(2000, [6, 5, 4, 255]))
        })
        .unwrap();
    assert_ne!(second, first);
    assert!(!structural_values(&saved_before.timeline).contains(&second.0));
    assert_eq!(
        reopened.project().timeline.clip(first),
        saved_before.timeline.clip(first)
    );
    one_undo(&mut reopened, &saved_before);
    saved.unchanged_file();
    fixture.unchanged_file();
}
