//! Strict empty-track domain and ordinary actor transaction safety, no source I/O.
use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{
    Annotation, Clip, ClipSource, Group, Project, SyncGroupId, Time,
    annotation::AudioVisualizerSource,
};
use egui::Context;
use serde_json::json;

fn picture() -> Clip {
    Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([10, 20, 30, 255]),
        Time::ZERO,
        None,
    )
}
fn edit(track: TrackId) -> Edit {
    Edit::RemoveTrack {
        track: U64(track.0),
    }
}
fn refuses(timeline: &mut Timeline, target: TrackId, expected: EditError) {
    let original = timeline.clone();
    assert_eq!(remove(timeline, target), Err(expected));
    assert_eq!(timeline, &original);
}
fn history(app: &EditorApp) -> (u64, Option<u64>, Option<u64>, bool) {
    (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    )
}

#[test]
fn remove_track_strict_wire_and_private_candidate_preserve_all_other_content_or_refuse() {
    for value in [0, 9_007_199_254_740_993, u64::MAX] {
        let wire = json!({"edit":"remove_track","track":value.to_string()});
        let operation: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(operation, Edit::RemoveTrack { track: U64(value) });
        assert!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::EditBatch {
                    operations: vec![operation.clone()]
                }
            }
            .validate()
            .is_ok()
        );
        assert_eq!(serde_json::to_value(operation).unwrap(), wire);
        let result = EditResult::RemoveTrack { track: U64(value) };
        assert_eq!(
            serde_json::from_value::<EditResult>(serde_json::to_value(result.clone()).unwrap())
                .unwrap(),
            result
        );
    }
    for bad in [
        json!({"edit":"remove_track"}),
        json!({"edit":"remove_track","track":null}),
        json!({"edit":"remove_track","track":1}),
        json!({"edit":"remove_track","track":1.0}),
        json!({"edit":"remove_track","track":"01"}),
        json!({"edit":"remove_track","track":"-1"}),
        json!({"edit":"remove_track","track":"+1"}),
        json!({"edit":"remove_track","track":"18446744073709551616"}),
        json!({"edit":"remove_track","track":"1","index":0}),
        json!({"edit":"remove_track","track":"1","force":true}),
    ] {
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|name| name == "remove_track")
    );
    let mut timeline = Timeline::with_tracks(3);
    let target = TrackId(9_007_199_254_740_993);
    timeline.tracks[1].id = target;
    timeline.tracks[0].name = Some("Retained literal".into());
    timeline.tracks[2].volume = 0.75;
    timeline.tracks[2].camera_exempt = true;
    timeline.insert_clip(0, picture()).unwrap();
    timeline
        .captions
        .add(Time::ZERO, Time::from_millis(500), "Retained cue".into());
    timeline.add_marker(Time::from_millis(600), "Retained marker");
    let original = timeline.clone();
    let mut expected = original.clone();
    expected.tracks.remove(1);
    remove(&mut timeline, target).unwrap();
    assert_eq!(timeline, expected);
    assert!(timeline.validate().is_ok());
    let mut only = Timeline::with_tracks(1);
    let only_target = only.tracks[0].id;
    remove(&mut only, only_target).unwrap();
    assert!(only.tracks.is_empty());
    assert!(only.validate().is_ok(), "no invented minimum track count");
    let mut missing = original.clone();
    refuses(&mut missing, TrackId(0), EditError::NotFound);
    let mut locked = original.clone();
    locked.tracks[1].locked = true;
    refuses(&mut locked, target, EditError::Locked);
    let mut duplicate = original.clone();
    duplicate.tracks[2].id = target;
    refuses(&mut duplicate, target, EditError::InvalidTime);
    let mut nonempty = original.clone();
    nonempty.insert_clip(1, picture()).unwrap();
    refuses(&mut nonempty, target, EditError::InvalidTime);
    let mut invalid = original.clone();
    invalid.tracks[0].clips[0].duration = Time::ZERO;
    refuses(&mut invalid, target, EditError::InvalidTime);

    // Existing visualizer references are valid before removal. The ordinary
    // command changes them to Unbound; the narrower API must refuse that write.
    let mut referenced = Timeline::with_tracks(2);
    let source = referenced.tracks[1].id;
    let mut visualizer = Annotation::audio_spectrum();
    visualizer.audio_source = AudioVisualizerSource::TrackPreMaster(source);
    let mut clip = picture();
    clip.source = ClipSource::Annotation(Box::new(visualizer));
    referenced.insert_clip(0, clip).unwrap();
    assert!(referenced.validate().is_ok());
    refuses(&mut referenced, source, EditError::InvalidTime);
    let mut singleton = Timeline::with_tracks(2);
    let target = singleton.tracks[1].id;
    let id = singleton.insert_clip(0, picture()).unwrap();
    let at = singleton.find(id).unwrap();
    singleton.tracks[at.track].clips[at.index].sync_group = Some(SyncGroupId(777));
    assert!(singleton.validate().is_ok());
    refuses(&mut singleton, target, EditError::InvalidTime);
}

#[test]
fn remove_track_actor_keeps_atomic_undo_local_namespace_and_refuses_stale_group_refresh() {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    let mut project = Project::default();
    project.timeline.add_track(2);
    let target = project.timeline.tracks[1].id;
    let locked = project.timeline.tracks[2].id;
    project.timeline.tracks[2].locked = true;
    let selected = project.timeline.insert_clip(0, picture()).unwrap();
    project
        .timeline
        .captions
        .add(Time::ZERO, Time::from_millis(500), "Manual cue".into());
    app.doc = Document::new(project, None);
    app.state.selection = vec![selected];
    app.state.playhead = Time::from_millis(700);
    app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(1000)));
    let original = app.root_project().clone();
    let h = history(&app);
    let ui = (
        app.state.selection.clone(),
        app.state.playhead,
        app.state.timeline.range,
    );
    for (operations, code) in [
        (vec![edit(target), edit(target)], Code::NotFound),
        (vec![edit(target), edit(locked)], Code::Locked),
    ] {
        let error = edits::apply(&mut app, &operations, "Refused empty track batch")
            .err()
            .unwrap();
        assert_eq!((error.code, error.operation), (code, Some(1)));
        assert_eq!(app.root_project(), &original);
        assert_eq!(history(&app), h);
    }
    let applied = edits::apply(&mut app, &[edit(target)], "Remove empty track").unwrap();
    assert!(applied.changed);
    assert_eq!(
        applied.operations,
        vec![EditResult::RemoveTrack {
            track: U64(target.0)
        }]
    );
    let mut expected = original.clone();
    expected.timeline.tracks.remove(1);
    assert_eq!(app.root_project(), &expected);
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.playhead,
            app.state.timeline.range
        ),
        ui
    );
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);

    let mut child = Timeline::with_tracks(2);
    let local = child.tracks[1].id;
    child.insert_clip(0, picture()).unwrap();
    let mut root = Project::default();
    let root_same_id = root.timeline.tracks[1].id;
    assert_eq!(
        local, root_same_id,
        "same public IDs are distinct local namespaces"
    );
    let mut group = picture();
    group.source = ClipSource::Group(Box::new(Group::new(child)));
    group.source_len = Some(group.duration);
    let group = root.timeline.insert_clip(0, group).unwrap();
    app.doc = Document::new(root, None);
    crate::ui::groups::navigate(&mut app, vec![group]);
    let original = app.root_project().clone();
    let applied = edits::apply(&mut app, &[edit(local)], "Remove focused empty track").unwrap();
    assert!(applied.changed);
    let mut expected = original.clone();
    let ClipSource::Group(child) = &mut expected.timeline.tracks[0].clips[0].source else {
        panic!()
    };
    child.timeline.tracks.remove(1);
    assert_eq!(app.root_project(), &expected);
    assert_eq!(app.root_project().timeline.tracks[1].id, root_same_id);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[0].locked = true);
    let locked = app.root_project().clone();
    let h = history(&app);
    assert_eq!(
        edits::apply(&mut app, &[edit(local)], "Locked ancestor")
            .err()
            .unwrap()
            .code,
        Code::Locked
    );
    assert_eq!(app.root_project(), &locked);
    assert_eq!(history(&app), h);
    app.doc.editor.apply_root_untracked(|p| {
        p.timeline.tracks[0].locked = false;
        let mut stale = picture();
        stale.duration = Time::from_millis(1000);
        stale.source_len = Some(stale.duration);
        let mut child = Timeline::with_tracks(1);
        child.insert_clip(0, picture()).unwrap();
        stale.source = ClipSource::Group(Box::new(Group::new(child)));
        p.timeline.insert_clip(1, stale).unwrap();
    });
    let stale = app.root_project().clone();
    let h = history(&app);
    assert_eq!(
        edits::apply(&mut app, &[edit(local)], "Stale Root refuses before merge")
            .err()
            .unwrap()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(app.root_project(), &stale);
    assert_eq!(history(&app), h);
}
