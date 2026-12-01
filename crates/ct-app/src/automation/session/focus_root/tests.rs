//! Conservative navigation admission, strict empty command and unchanged model/history.
use super::*;
use crate::{document::Document, settings::Settings};
use ct_model::{Clip, ClipSource, Group, Project, Time, Timeline};
use serde_json::json;

fn request(session: &Session, app: &EditorApp, sequence: u64) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(session.document_ref(app)),
        command: Command::FocusRoot {},
    }
}

#[test]
fn focus_root_strict_wire_noop_and_live_locked_stale_owner_guards() {
    let command = json!({"command":"focus_root"});
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<Command>(command.clone()).unwrap()).unwrap(),
        command
    );
    for (key, value) in [
        ("path", json!([])),
        ("clip", json!("1")),
        ("at", json!("0")),
    ] {
        let mut malformed = command.clone();
        malformed[key] = value;
        assert!(serde_json::from_value::<Command>(malformed).is_err());
    }
    assert!(
        Capabilities::default()
            .commands
            .iter()
            .any(|tag| tag == "focus_root")
    );
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let picture = || {
        Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Color([10, 30, 50, 255]),
            Time::ZERO,
            None,
        )
    };
    let mut project = Project::default();
    project.timeline.insert_clip(0, picture()).unwrap();
    let mut child = Timeline::with_tracks(1);
    child.insert_clip(0, picture()).unwrap();
    let group = project
        .timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();
    app.doc = Document::new(project, None);
    let mut session = Session::new(&app, "focus-root-test-session".into()).unwrap();
    let original = app.root_project().clone();
    let root_ref = session.document_ref(&app);
    app.player.play();
    app.state.preview_time = Some(Time(17));
    let history = (
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
        app.doc.editor.identity_epoch(),
    );
    let mut missing = request(&session, &app, 1);
    missing.document = None;
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, missing)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let req = request(&session, &app, 2);
    let reply = session.dispatch(&mut app, &ctx, req.clone());
    assert_eq!(
        reply.result,
        Ok(Outcome::FocusChanged {
            document: root_ref.clone(),
            changed: false
        })
    );
    assert_eq!(
        serde_json::from_value::<Reply>(serde_json::to_value(&reply).unwrap()).unwrap(),
        reply
    );
    assert_eq!(session.dispatch(&mut app, &ctx, req), reply);
    assert!(app.player.is_playing());
    assert_eq!(app.state.preview_time, Some(Time(17)));
    assert_eq!(session.document_ref(&app), root_ref);
    assert_eq!(app.root_project(), &original);
    assert_eq!(
        (
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id(),
            app.doc.is_dirty(),
            app.doc.editor.identity_epoch()
        ),
        history
    );

    crate::ui::groups::open(&mut app, group);
    let child_ref = session.document_ref(&app);
    app.reopen_live_edit(None, "Human typing remains open");
    let live = request(&session, &app, 3);
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, live)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    assert!(app.has_open_live_edit());
    assert_eq!(app.doc.editor.path(), &[group]);
    app.finish_live_edit();
    // Explicit raw setup of the locked ancestor; the navigation command never
    // unlocks or changes it, even though returning root is normally possible.
    app.doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[1].locked = true);
    let locked = app.root_project().clone();
    let locked_history = (
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    );
    let req = request(&session, &app, 4);
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, req)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    assert_eq!(app.doc.editor.path(), &[group]);
    assert_eq!(app.root_project(), &locked);
    assert_eq!(
        (
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id(),
            app.doc.is_dirty()
        ),
        locked_history
    );
    app.doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[1].locked = false);
    let mut stale = request(&session, &app, 5);
    stale.document = Some(child_ref);
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(app.doc.editor.path(), &[group]);
    assert_eq!(app.root_project(), &original);
    // BEGIN approved-root-end-control: no ordinary root end() may evaluate overflow.
    let old_start = app.root_project().timeline.tracks[0].clips[0].start;
    app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[0].clips[0].start = Time(i64::MAX);
    });
    let malformed_root = app.root_project().clone();
    let malformed_history = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    );
    let malformed_ui = (
        app.state.selection.clone(),
        app.state.timeline.captions.selected,
        app.state.playhead,
        app.state.timeline.range,
        app.state.preview_time,
        app.player.is_playing(),
        app.doc.editor.path().to_vec(),
    );
    let mut malformed_session = Session::new(&app, "focus-root-overflow-control".into()).unwrap();
    let malformed_request = request(&malformed_session, &app, 1);
    assert_eq!(
        malformed_session
            .dispatch(&mut app, &ctx, malformed_request)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    assert_eq!(app.root_project(), &malformed_root);
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id(),
            app.doc.is_dirty()
        ),
        malformed_history
    );
    assert_eq!(
        (
            app.state.selection.clone(),
            app.state.timeline.captions.selected,
            app.state.playhead,
            app.state.timeline.range,
            app.state.preview_time,
            app.player.is_playing(),
            app.doc.editor.path().to_vec()
        ),
        malformed_ui
    );
    app.doc.editor.apply_root_untracked(|project| {
        project.timeline.tracks[0].clips[0].start = old_start;
    });
    assert_eq!(app.root_project(), &original);
    // END approved-root-end-control.
    let replacement = app.doc.editor.clone();
    let previous = std::mem::replace(&mut app.doc.editor, replacement);
    let req = request(&session, &app, 6);
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, req)
            .result
            .unwrap_err()
            .code,
        Code::WrongDocument
    );
    assert!(session.is_revoked());
    assert_eq!(app.doc.editor.path(), &[group]);
    app.doc.editor = previous;
    let req = request(&session, &app, 6);
    assert_eq!(
        session
            .dispatch(&mut app, &ctx, req)
            .result
            .unwrap_err()
            .code,
        Code::Revoked
    );
    assert_eq!(app.root_project(), &original);
}
