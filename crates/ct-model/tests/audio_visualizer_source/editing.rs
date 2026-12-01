use super::*;

#[test]
fn deleting_target_unbinds_only_local_dependents_in_one_undo_step() {
    let local = bound_timeline();
    let target = local.tracks[1].id;
    let mut project = Project::default();
    project.timeline = local.clone();
    let nested_track = project.timeline.tracks.len();
    project.timeline.add_track(nested_track);
    insert_group(&mut project.timeline, nested_track, local);
    let before = project.clone();
    let mut editor = Editor::new(project);
    editor
        .apply("Delete source track", |project| {
            project.timeline.remove_track(1)
        })
        .unwrap();
    let after = editor.project().clone();
    assert_eq!(annotation(&after.timeline, 0).audio_source, Source::Unbound);
    assert_eq!(
        annotation(child(&after.timeline, 1), 0).audio_source,
        Source::TrackPreMaster(target),
        "same numeric child ID is a separate owner"
    );
    after.timeline.validate().unwrap();
    assert_eq!(after.required_version(), 15);
    assert!(editor.undo());
    assert_eq!(editor.project(), &before);
    assert!(
        !editor.can_undo(),
        "one deletion must make one history entry"
    );
    assert!(editor.redo());
    assert_eq!(editor.project(), &after);
}

#[test]
fn locked_target_delete_is_atomic_and_track_reordering_preserves_identity() {
    let mut project = Project::default();
    project.timeline = bound_timeline();
    project.timeline.tracks[1].locked = true;
    let before = project.clone();
    let mut editor = Editor::new(project);
    assert!(
        editor
            .apply("Delete", |project| project.timeline.remove_track(1))
            .is_err()
    );
    assert_eq!(editor.project(), &before);
    assert!(!editor.can_undo());

    let mut timeline = before.timeline;
    let target = timeline.tracks[1].id;
    timeline.move_track(1, 0).unwrap();
    assert_eq!(
        annotation(&timeline, 1).audio_source,
        Source::TrackPreMaster(target)
    );
    timeline.validate().unwrap();
}

#[test]
fn housekeeping_retains_referenced_empty_track_but_not_unrelated_empty_tail() {
    let mut timeline = bound_timeline();
    let target = timeline.tracks[1].id;
    timeline.add_track(2);
    timeline.trim_empty_tracks(1);
    assert_eq!(
        timeline.tracks.len(),
        2,
        "remove unrelated tail, retain referenced empty bus"
    );
    assert_eq!(timeline.tracks[1].id, target);
    assert!(timeline.tracks[1].clips.is_empty());
    timeline.validate().unwrap();

    annotation_mut(&mut timeline, 0).audio_source = Source::Unbound;
    timeline.trim_empty_tracks(1);
    assert_eq!(timeline.tracks.len(), 1);
    assert_eq!(annotation(&timeline, 0).audio_source, Source::Unbound);
    timeline.validate().unwrap();
}

#[test]
fn nested_binding_does_not_retain_unreferenced_parent_track_with_same_number() {
    let mut parent = Timeline::with_tracks(2);
    insert_group(&mut parent, 0, bound_timeline());
    parent.trim_empty_tracks(1);
    assert_eq!(parent.tracks.len(), 1);
    assert_eq!(child(&parent, 0).tracks.len(), 2);
    parent.validate().unwrap();
}
