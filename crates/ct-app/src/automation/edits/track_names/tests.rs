use super::*;
use crate::{
    EditorApp,
    automation::{edits, protocol::*, session::Session},
    document::Document,
};
use ct_model::{Clip, ClipSource, Group, Project, Time};
use egui::Context;
use serde_json::json;

fn edit(track: TrackId, name: Option<&str>) -> Edit {
    Edit::RenameTrack {
        track: U64(track.0),
        name: name.map_or(TrackName::None, |value| TrackName::Name(value.into())),
    }
}
fn request(sequence: u64, document: Option<DocumentRef>, operations: Vec<Edit>) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document,
        command: Command::EditBatch { operations },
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
fn track_name_dto_requires_nullable_literal_utf8_and_refuses_other_fields() {
    for name in [json!(null), json!(""), json!("  <literal>&界\n  ")] {
        let value = json!({"edit":"rename_track","track":"18446744073709551615","name":name});
        let parsed: Edit = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(&parsed).unwrap(), value);
        assert!(request(1, None, vec![parsed]).validate().is_ok());
    }
    for value in [
        json!({"edit":"rename_track","track":"1"}),
        json!({"edit":"rename_track","track":"1","name":1}),
        json!({"edit":"rename_track","track":"1","name":false}),
        json!({"edit":"rename_track","track":"1","name":[]}),
        json!({"edit":"rename_track","track":"1","name":{}}),
        json!({"edit":"rename_track","track":1,"name":"x"}),
        json!({"edit":"rename_track","track":"01","name":"x"}),
        json!({"edit":"rename_track","track":"1","name":"x","muted":true}),
        json!({"edit":"rename_track","track":"1","name":"x","clip":"1"}),
    ] {
        assert!(serde_json::from_value::<Edit>(value).is_err());
    }
    for name in [
        "x".repeat(MAX_TEXT_BYTES + 1),
        "界".repeat(MAX_TEXT_BYTES / 3 + 1),
        "bad\0name".into(),
    ] {
        assert_eq!(
            request(1, None, vec![edit(TrackId(1), Some(&name))])
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
    }
    let boundary = "界".repeat(MAX_TEXT_BYTES / 3) + "x";
    assert_eq!(boundary.len(), MAX_TEXT_BYTES);
    assert!(
        request(1, None, vec![edit(TrackId(1), Some(&boundary))])
            .validate()
            .is_ok()
    );
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|name| name == "rename_track")
    );
}

#[test]
fn track_name_batch_preserves_literal_fields_atomic_history_and_current_scope_authority() {
    let ctx = Context::default();
    let mut project = Project::default();
    project.timeline = Timeline::with_tracks(3);
    for track in &mut project.timeline.tracks {
        track.magnetic = false;
    }
    project.timeline.tracks[0].name = Some("Recording source".into());
    project.timeline.tracks[0].height = Some(96);
    project.timeline.tracks[0].volume = 0.75;
    project.timeline.tracks[0].camera_exempt = true;
    project.timeline.tracks[1].locked = true;
    let target = project.timeline.tracks[0].id;
    let locked = project.timeline.tracks[1].id;
    let clip = Clip::new(
        Time::ZERO,
        Time::from_millis(2000),
        ClipSource::Color([20, 40, 60, 255]),
        Time::ZERO,
        None,
    );
    let selected = project.timeline.insert_clip(0, clip).unwrap();
    project.timeline.captions.add(
        Time::from_millis(100),
        Time::from_millis(500),
        "Retained manual caption".into(),
    );
    let mut child = Timeline::with_tracks(1);
    child.tracks[0].id = target; // Same public ID in a distinct saved scope.
    child.tracks[0].name = Some("Child original".into());
    child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Color([60, 40, 20, 255]),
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
    let mut app = EditorApp::new_without_playback(&ctx, crate::app::tests::settings(), None, None);
    app.doc = Document::new(project, None);
    app.state.selection = vec![selected];
    app.state.playhead = Time::from_millis(400);
    app.state.timeline.range = Some((Time::from_millis(200), Time::from_millis(700)));
    let original = app.root_project().clone();
    let initial = history(&app);
    assert!(
        !edits::apply(
            &mut app,
            &[edit(target, Some("Recording source"))],
            "Same name"
        )
        .unwrap()
        .changed
    );
    assert_eq!(app.root_project(), &original);
    assert_eq!(history(&app), initial);
    for (operations, code, at) in [
        (
            vec![edit(target, Some("tentative")), edit(locked, None)],
            Code::Locked,
            1,
        ),
        (
            vec![
                edit(target, Some("tentative")),
                edit(TrackId(u64::MAX), None),
            ],
            Code::NotFound,
            1,
        ),
        (vec![edit(locked, None)], Code::Locked, 0),
    ] {
        let failure = edits::apply(&mut app, &operations, "Refused atomic rename")
            .err()
            .unwrap();
        assert_eq!((failure.code, failure.operation), (code, Some(at)));
        assert_eq!(app.root_project(), &original);
        assert_eq!(history(&app), initial);
    }
    let literal = "  <recording>&界\n  ";
    let result =
        edits::apply(&mut app, &[edit(target, Some(literal))], "Rename one track").unwrap();
    assert!(result.changed);
    assert_eq!(
        result.operations,
        vec![EditResult::RenameTrack {
            track: U64(target.0)
        }]
    );
    let mut expected = original.clone();
    expected.timeline.tracks[0].name = Some(literal.into());
    assert_eq!(
        app.root_project(),
        &expected,
        "only the literal name changes; explicit sync/link and all other fields remain exact"
    );
    assert_eq!(app.state.selection, vec![selected]);
    assert_eq!(app.state.playhead, Time::from_millis(400));
    assert_eq!(
        app.state.timeline.range,
        Some((Time::from_millis(200), Time::from_millis(700)))
    );
    let directory = tempfile::tempdir().unwrap();
    let saved = directory.path().join("track-name.ctproj");
    app.doc.save_as(&saved).unwrap();
    assert_eq!(Document::open(&saved).unwrap().root_project(), &expected);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    for value in [Some(""), None] {
        assert!(
            edits::apply(&mut app, &[edit(target, value)], "Exact nullable name")
                .unwrap()
                .changed
        );
        assert_eq!(app.project().timeline.tracks[0].name.as_deref(), value);
    }
    // Ambiguous IDs inside this one focused timeline must not choose its first row.
    app.doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[2].id = target);
    let ambiguous = app.root_project().clone();
    let before = history(&app);
    assert_eq!(
        edits::apply(
            &mut app,
            &[edit(target, Some("must refuse"))],
            "Duplicate ID"
        )
        .err()
        .unwrap()
        .code,
        Code::InvalidEdit
    );
    assert_eq!(app.root_project(), &ambiguous);
    assert_eq!(history(&app), before);
    // Restore only the generated corrupt fixture, then test ordinary session guards.
    app.doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[2].id = original.timeline.tracks[2].id);
    let mut session = Session::new(&app, "track-name-authority-token".into()).unwrap();
    let root_ref = session.document_ref(&app);
    assert!(app.doc.editor.focus(vec![group]));
    let before = app.root_project().clone();
    let h = history(&app);
    assert_eq!(
        session
            .dispatch(
                &mut app,
                &ctx,
                request(1, Some(root_ref), vec![edit(target, Some("wrong scope"))])
            )
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(app.root_project(), &before);
    assert_eq!(history(&app), h);
    let current = session.document_ref(&app);
    assert!(matches!(
        session
            .dispatch(
                &mut app,
                &ctx,
                request(2, Some(current), vec![edit(target, Some("Child literal"))])
            )
            .result,
        Ok(Outcome::Edited { changed: true, .. })
    ));
    assert_eq!(
        app.project().timeline.tracks[0].name.as_deref(),
        Some("Child literal")
    );
    assert_eq!(
        app.root_project().timeline.tracks[0],
        before.timeline.tracks[0]
    );
    app.doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[2].locked = true);
    let current = session.document_ref(&app);
    let before = app.root_project().clone();
    let h = history(&app);
    assert_eq!(
        session
            .dispatch(
                &mut app,
                &ctx,
                request(3, Some(current), vec![edit(target, Some("Child literal"))])
            )
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    assert_eq!(app.root_project(), &before);
    assert_eq!(history(&app), h);
    app.doc.editor = app.doc.editor.clone();
    let reused = session.document_ref(&app);
    assert_eq!(
        session
            .dispatch(
                &mut app,
                &ctx,
                request(4, Some(reused), vec![edit(target, Some("new owner"))])
            )
            .result
            .unwrap_err()
            .code,
        Code::WrongDocument
    );
    assert_eq!(app.root_project(), &before);
    assert_eq!(history(&app), h);
}
