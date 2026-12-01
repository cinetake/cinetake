use super::*;

#[test]
fn copied_dependency_follows_actual_spill_destination_for_whole_and_range_copy() {
    for range_copy in [false, true] {
        let (origin, audio, view) = pair();
        let content = if range_copy {
            origin.copy_range(Time::ZERO, s(1))
        } else {
            origin.copy_clips(&[view, audio])
        };
        assert!(!content.preserve_external_audio_sources);
        assert_eq!(
            content.source_tracks,
            vec![(0, origin.tracks[0].id), (1, origin.tracks[1].id)]
        );
        let mut destination = Timeline::with_tracks(5);
        // IDs deliberately collide with the origin; the actual placement starts
        // at track 2 and spills over locked track 2 into free track 3.
        destination.tracks[2].locked = true;
        let ids = destination.paste(&content, s(4), 2).unwrap();
        let actual = destination.find(ids[0]).unwrap().track;
        assert_eq!(actual, 3);
        assert_eq!(
            source(&destination, ids[1]),
            Source::TrackPreMaster(destination.tracks[3].id)
        );
        assert_ne!(destination.tracks[3].id, origin.tracks[0].id);
        destination.validate().unwrap();
        assert_eq!(
            source(&origin, view),
            Source::TrackPreMaster(origin.tracks[0].id)
        );
    }
}

#[test]
fn a_copied_track_split_across_destinations_becomes_unbound_even_with_same_scope_proof() {
    let (mut origin, audio, view) = pair();
    let later = color(&mut origin, 0, 2, 1);
    let mut content = origin.copy_clips(&[audio, later, view]);
    for proven_same_scope in [false, true] {
        let mut destination = origin.clone();
        // At the paste time the first source clip spills while the second fits
        // its requested track. The source track has no single copied destination.
        color(&mut destination, 0, 5, 1);
        content.preserve_external_audio_sources = proven_same_scope;
        let ids = destination.paste(&content, s(5), 0).unwrap();
        assert_ne!(
            destination.find(ids[0]).unwrap().track,
            destination.find(ids[1]).unwrap().track
        );
        assert_eq!(source(&destination, ids[2]), Source::Unbound);
        assert_eq!(
            source(&destination, view),
            Source::TrackPreMaster(origin.tracks[0].id)
        );
        destination.validate().unwrap();
    }
}

#[test]
fn external_missing_and_ambiguous_clipboard_metadata_never_attach_by_numeric_coincidence() {
    let (origin, audio, view) = pair();
    let complete = origin.copy_clips(&[audio, view]);
    let external = origin.copy_clips(&[view]);
    let mut missing = complete.clone();
    missing.source_tracks.clear();
    let mut duplicate_offset = complete.clone();
    duplicate_offset
        .source_tracks
        .push(duplicate_offset.source_tracks[0]);
    let mut duplicate_origin = complete.clone();
    duplicate_origin.source_tracks[1].1 = duplicate_origin.source_tracks[0].1;
    for content in [external, missing, duplicate_offset, duplicate_origin] {
        let mut destination = Timeline::with_tracks(5);
        let ids = destination.paste(&content, s(5), 2).unwrap();
        assert_eq!(source(&destination, *ids.last().unwrap()), Source::Unbound);
        destination.validate().unwrap();
    }
    let mut same_scope = origin.copy_clips(&[view]);
    same_scope.preserve_external_audio_sources = true;
    let mut destination = origin.clone();
    destination.tracks[2].id = destination.tracks[0].id;
    let ids = destination.paste(&same_scope, s(5), 1).unwrap();
    assert_eq!(
        source(&destination, ids[0]),
        Source::Unbound,
        "even explicit same-scope proof cannot choose an ambiguous target ID"
    );
}

#[test]
fn copying_an_entire_nested_composition_keeps_its_own_namespace() {
    let (inside, _, view) = pair();
    let mut parent = Timeline::with_tracks(2);
    let wrapper = parent
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                s(1),
                ClipSource::Group(Box::new(Group::new(inside))),
                Time::ZERO,
                Some(s(1)),
            ),
        )
        .unwrap();
    let content = parent.copy_clips(&[wrapper]);
    let ids = parent.paste(&content, s(3), 1).unwrap();
    let original = child(&parent, wrapper);
    let copied = child(&parent, ids[0]);
    assert_eq!(
        source(original, view),
        Source::TrackPreMaster(original.tracks[0].id)
    );
    let copied_view = copied.tracks[1].clips[0].id;
    assert_eq!(
        source(copied, copied_view),
        Source::TrackPreMaster(copied.tracks[0].id)
    );
    assert_ne!(copied.tracks[0].id, original.tracks[0].id);
    parent.validate().unwrap();
}

#[test]
fn one_paste_owns_one_undo_and_late_failure_preserves_all_state() {
    let (origin, audio, view) = pair();
    let content = origin.copy_clips(&[audio, view]);
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(3);
    let before = project.clone();
    let mut editor = Editor::new(project);
    let ids = editor
        .apply("Paste", |project| project.timeline.paste(&content, s(5), 1))
        .unwrap();
    let after = editor.project().clone();
    assert_eq!(
        source(&after.timeline, ids[1]),
        Source::TrackPreMaster(after.timeline.tracks[1].id)
    );
    assert!(editor.undo());
    assert_eq!(editor.project(), &before);
    assert!(!editor.can_undo());
    assert!(editor.redo());
    assert_eq!(editor.project(), &after);

    let mut bad = content;
    bad.clips[1].1.duration = Time(1);
    assert!(
        editor
            .apply("Invalid paste", |project| project.timeline.paste(
                &bad,
                s(8),
                1
            ))
            .is_err()
    );
    assert_eq!(editor.project(), &after);
    assert!(editor.undo());
    assert_eq!(
        editor.project(),
        &before,
        "failed paste adds no history entry or allocated IDs"
    );
}
