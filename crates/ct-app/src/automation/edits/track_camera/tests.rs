//! Exact saved-field edit, with normal atomic/scoped editor admission.
use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*},
    document::Document,
};
use ct_model::{Clip, ClipSource, Group, Project, Time};
use egui::Context;
use serde_json::json;

fn edit(track: TrackId, camera_exempt: bool) -> Edit {
    Edit::SetTrackCameraExempt {
        track: U64(track.0),
        camera_exempt,
    }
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
fn track_camera_wire_unique_local_identity_locks_and_atomic_scope_are_exact() {
    let valid = json!({"edit":"set_track_camera_exempt","track":"18446744073709551615","camera_exempt":true});
    let parsed: Edit = serde_json::from_value(valid.clone()).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), valid);
    for bad in [
        json!({"edit":"set_track_camera_exempt","track":"1"}),
        json!({"edit":"set_track_camera_exempt","camera_exempt":false}),
        json!({"edit":"set_track_camera_exempt","track":1,"camera_exempt":false}),
        json!({"edit":"set_track_camera_exempt","track":"01","camera_exempt":false}),
        json!({"edit":"set_track_camera_exempt","track":"-1","camera_exempt":false}),
        json!({"edit":"set_track_camera_exempt","track":"1","camera_exempt":null}),
        json!({"edit":"set_track_camera_exempt","track":"1","camera_exempt":0}),
        json!({"edit":"set_track_camera_exempt","track":"1","camera_exempt":"false"}),
        json!({"edit":"set_track_camera_exempt","track_index":"0","camera_exempt":false}),
        json!({"edit":"set_track_camera_exempt","track":"1","camera_exempt":false,"hidden":true}),
    ] {
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    let result = EditResult::SetTrackCameraExempt {
        track: U64(u64::MAX),
    };
    assert_eq!(
        serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
        result
    );
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|name| name == "set_track_camera_exempt")
    );

    let target = TrackId(9_007_199_254_740_993);
    let locked = TrackId(77);
    let child_id = TrackId(777);
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(3);
    project.timeline.tracks[0].id = target;
    project.timeline.tracks[0].name = Some("Retained track".into());
    project.timeline.tracks[0].volume = 0.75;
    project.timeline.tracks[0].ducking = Some(ct_model::audio::Ducking::default());
    project.timeline.tracks[1].id = locked;
    project.timeline.tracks[1].locked = true;
    let mut child = Timeline::with_tracks(1);
    child.tracks[0].id = child_id;
    child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Color([10, 30, 50, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let group = project
        .timeline
        .insert_clip(
            2,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    let original = project.timeline.clone();
    for missing in [TrackId(0), child_id, TrackId(u64::MAX)] {
        assert_eq!(
            set(&mut project.timeline, missing, true),
            Err(EditError::NotFound)
        );
        assert_eq!(project.timeline, original, "no index or child fallback");
    }
    assert_eq!(
        set(&mut project.timeline, locked, false),
        Err(EditError::Locked)
    );
    assert_eq!(project.timeline, original, "locked equality is refused");
    let mut duplicate = original.clone();
    duplicate.tracks[2].id = target;
    let duplicated = duplicate.clone();
    assert!(matches!(
        set(&mut duplicate, target, true),
        Err(EditError::UnsupportedGroup(_))
    ));
    assert_eq!(duplicate, duplicated);
    set(&mut project.timeline, target, true).unwrap();
    let mut expected = original.clone();
    expected.tracks[0].camera_exempt = true;
    assert_eq!(project.timeline, expected, "only the saved boolean changes");
    set(&mut project.timeline, target, true).unwrap();
    assert_eq!(project.timeline, expected);
    project.timeline = original;

    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    app.doc = Document::new(project, None);
    let original = app.root_project().clone();
    let before = history(&app);
    assert!(
        !edits::apply(&mut app, &[edit(target, false)], "Same camera exemption")
            .unwrap()
            .changed
    );
    assert_eq!(history(&app), before);
    let failure = edits::apply(
        &mut app,
        &[edit(target, true), edit(locked, false)],
        "Atomic camera flags",
    )
    .err()
    .unwrap();
    assert_eq!((failure.code, failure.operation), (Code::Locked, Some(1)));
    assert_eq!(app.root_project(), &original);
    assert_eq!(history(&app), before);

    app.doc
        .editor
        .apply_untracked(|p| p.timeline.tracks[2].locked = true);
    assert!(app.doc.editor.focus(vec![group]));
    let locked_root = app.root_project().clone();
    let before = history(&app);
    assert_eq!(
        edits::apply(&mut app, &[edit(child_id, false)], "Ancestor lock")
            .err()
            .unwrap()
            .code,
        Code::Locked
    );
    assert_eq!(app.root_project(), &locked_root);
    assert_eq!(history(&app), before);
    assert!(app.doc.editor.focus(Vec::new()));
    app.doc
        .editor
        .apply_untracked(|p| p.timeline.tracks[2].locked = false);
    assert!(app.doc.editor.focus(vec![group]));
    let original = app.root_project().clone();
    assert_eq!(
        edits::apply(&mut app, &[edit(target, true)], "No root fallback")
            .err()
            .unwrap()
            .code,
        Code::NotFound
    );
    assert_eq!(app.root_project(), &original);
    assert!(
        edits::apply(
            &mut app,
            &[edit(child_id, true)],
            "Focused camera exemption"
        )
        .unwrap()
        .changed
    );
    let mut expected = original.clone();
    let ClipSource::Group(child) = &mut expected.timeline.tracks[2].clips[0].source else {
        panic!("saved group expected")
    };
    child.timeline.tracks[0].camera_exempt = true;
    assert_eq!(app.root_project(), &expected);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
}
