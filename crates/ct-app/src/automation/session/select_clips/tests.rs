//! Selection is runtime UI state with real transition identity, never a model edit.
use super::*;
use crate::{document::Document, settings::Settings};
use ct_model::{Clip, ClipSource, Group, Project, Time, Timeline};
use egui::Context;
use serde_json::json;
use std::sync::Arc;

fn request(session: &Session, app: &EditorApp, sequence: u64, clips: Vec<U64>) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(session.document_ref(app)),
        command: Command::SelectClips { clips },
    }
}
fn run(session: &mut Session, app: &mut EditorApp, ctx: &Context, req: Request) -> Reply {
    let project = app.root_project().clone();
    let history = (
        app.doc.editor.revision(),
        app.doc.editor.undo_id(),
        app.doc.editor.redo_id(),
        app.doc.is_dirty(),
    );
    let times = (app.state.playhead, app.state.timeline.range);
    let result = session.dispatch(app, ctx, req);
    assert_eq!(app.root_project(), &project);
    assert_eq!(
        (
            app.doc.editor.revision(),
            app.doc.editor.undo_id(),
            app.doc.editor.redo_id(),
            app.doc.is_dirty()
        ),
        history
    );
    assert_eq!(
        (app.state.playhead, app.state.timeline.range),
        times,
        "idle no-preview selection never changes view times"
    );
    result
}
fn selected(reply: Reply, changed: bool, document: &DocumentRef) {
    assert_eq!(
        reply.result.unwrap(),
        Outcome::SelectionChanged {
            document: document.clone(),
            changed
        }
    );
}
#[test]
fn select_clips_controller_is_strict_inert_on_noop_and_keeps_selection_authority_sticky() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let valid = json!({"command":"select_clips","clips":["18446744073709551615","0"]});
    let parsed: Command = serde_json::from_value(valid.clone()).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), valid);
    for bad in [
        json!({"command":"select_clips"}),
        json!({"command":"select_clips","clips":null}),
        json!({"command":"select_clips","clips":[1]}),
        json!({"command":"select_clips","clips":["01"]}),
        json!({"command":"select_clips","clips":[],"track":"0"}),
    ] {
        assert!(serde_json::from_value::<Command>(bad).is_err());
    }
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut project = Project::default();
    project.timeline.add_track(2);
    let picture = || {
        Clip::new(
            Time::ZERO,
            Time::from_millis(2000),
            ClipSource::Color([20, 40, 60, 255]),
            Time::ZERO,
            None,
        )
    };
    let a = project.timeline.insert_clip(0, picture()).unwrap();
    let b = project.timeline.insert_clip(1, picture()).unwrap();
    project.timeline.link_clips(&[a, b]).unwrap();
    project.timeline.tracks[1].locked = true;
    let mut child = Timeline::with_tracks(1);
    let child_id = child.insert_clip(0, picture()).unwrap();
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
    project.timeline.tracks[2].locked = true;
    let cue = project.timeline.captions.add(
        Time::ZERO,
        Time::from_millis(1000),
        "Retained caption".into(),
    );
    app.doc = Document::new(project, None);
    app.set_selection(vec![a]);
    app.state.playhead = Time::from_millis(333) + Time(7);
    app.state.timeline.range = Some((Time::from_millis(100), Time::from_millis(700)));
    let mut session = Session::new(&app, "owned-select-fixture-token".into()).unwrap();
    let document = session.document_ref(&app);
    let token = crate::ui::audio_stream::selection_owner(&app);
    let req = request(&session, &app, 1, vec![U64(a.0)]);
    selected(run(&mut session, &mut app, &ctx, req), false, &document);
    assert!(Arc::ptr_eq(
        &token,
        &crate::ui::audio_stream::selection_owner(&app)
    ));
    let req = request(&session, &app, 2, vec![U64(b.0), U64(a.0)]);
    selected(run(&mut session, &mut app, &ctx, req), true, &document);
    assert_eq!(
        app.state.selection,
        vec![b, a],
        "local locked content is selectable; supplied order is exact"
    );
    let current = crate::ui::audio_stream::selection_owner(&app);
    assert!(!Arc::ptr_eq(&token, &current));
    let req = request(&session, &app, 3, vec![U64(b.0), U64(a.0)]);
    selected(run(&mut session, &mut app, &ctx, req), false, &document);
    assert!(Arc::ptr_eq(
        &current,
        &crate::ui::audio_stream::selection_owner(&app)
    ));
    crate::ui::captions::select(&mut app, Some(cue));
    let req = request(&session, &app, 4, vec![U64(b.0), U64(a.0)]);
    selected(run(&mut session, &mut app, &ctx, req), true, &document);
    assert_eq!(app.state.timeline.captions.selected, None);
    assert!(
        Arc::ptr_eq(&current, &crate::ui::audio_stream::selection_owner(&app)),
        "caption-only clear is not a fabricated clip transition"
    );
    let req = request(&session, &app, 5, vec![]);
    selected(run(&mut session, &mut app, &ctx, req), true, &document);
    assert!(app.state.selection.is_empty());
    let req = request(&session, &app, 6, vec![]);
    selected(run(&mut session, &mut app, &ctx, req), false, &document);
    let req = request(&session, &app, 7, vec![U64(a.0)]);
    selected(run(&mut session, &mut app, &ctx, req), true, &document);
    let first_a = crate::ui::audio_stream::selection_owner(&app);
    let req = request(&session, &app, 8, vec![U64(b.0)]);
    selected(run(&mut session, &mut app, &ctx, req), true, &document);
    assert_eq!(
        app.state.selection,
        vec![b],
        "no automatic linked-group expansion"
    );
    let req = request(&session, &app, 9, vec![U64(a.0)]);
    selected(run(&mut session, &mut app, &ctx, req), true, &document);
    assert!(
        !Arc::ptr_eq(&first_a, &crate::ui::audio_stream::selection_owner(&app)),
        "A->B->A cannot revive old source-bound selection authority"
    );
    for (sequence, clips, code) in [
        (10, vec![U64(a.0), U64(a.0)], Code::InvalidRequest),
        (
            11,
            (0..65).map(|i| U64(10000 + i)).collect(),
            Code::InvalidRequest,
        ),
        (12, vec![U64(u64::MAX)], Code::NotFound),
        (13, vec![U64(child_id.0)], Code::NotFound),
    ] {
        let before = app.state.selection.clone();
        let token = crate::ui::audio_stream::selection_owner(&app);
        let req = request(&session, &app, sequence, clips);
        assert_eq!(
            run(&mut session, &mut app, &ctx, req)
                .result
                .unwrap_err()
                .code,
            code
        );
        assert_eq!(app.state.selection, before);
        assert!(Arc::ptr_eq(
            &token,
            &crate::ui::audio_stream::selection_owner(&app)
        ));
    }
    app.doc.editor.apply_untracked(|project| {
        let duplicate = project.timeline.clip(a).unwrap().clone();
        project.timeline.tracks[1].clips.push(duplicate);
    });
    let req = request(&session, &app, 14, vec![U64(a.0)]);
    assert_eq!(
        run(&mut session, &mut app, &ctx, req)
            .result
            .unwrap_err()
            .code,
        Code::InvalidEdit
    );
    app.doc.editor.apply_untracked(|project| {
        let _ = project.timeline.tracks[1].clips.pop();
    });
    let stale = request(&session, &app, 15, vec![]);
    app.doc
        .editor
        .apply_untracked(|project| project.timeline.tracks[0].name = Some("New revision".into()));
    assert_eq!(
        run(&mut session, &mut app, &ctx, stale)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let undo = app.doc.editor.undo_id();
    app.reopen_live_edit(undo, "Selection must not finish human typing");
    let req = request(&session, &app, 16, vec![U64(a.0)]);
    assert_eq!(
        run(&mut session, &mut app, &ctx, req)
            .result
            .unwrap_err()
            .code,
        Code::Busy
    );
    assert!(app.has_open_live_edit());
    app.finish_live_edit();
    assert!(app.doc.editor.focus(vec![group]));
    let req = request(&session, &app, 17, vec![]);
    assert_eq!(
        run(&mut session, &mut app, &ctx, req)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    assert!(app.doc.editor.focus(Vec::new()));
    let cloned = app.doc.editor.clone();
    app.doc.editor = cloned;
    let req = request(&session, &app, 18, vec![]);
    assert_eq!(
        run(&mut session, &mut app, &ctx, req)
            .result
            .unwrap_err()
            .code,
        Code::WrongDocument
    );
    assert!(session.is_revoked());
}
