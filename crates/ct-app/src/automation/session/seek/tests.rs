//! Exact paused view changes and refusal-before-write; no media/output device fixtures.
use super::*;
use crate::{document::Document, settings::Settings};
use ct_model::{Clip, ClipId, ClipSource, Group, Project, Time, Timeline};
use std::sync::Arc;

fn fixture() -> (Context, EditorApp, ClipId) {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut p = Project::default();
    let id = p
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(2000),
                ClipSource::Color([30, 70, 110, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    p.timeline.captions.add(
        Time::from_millis(1500),
        Time::from_millis(2500),
        "Retained caption".into(),
    );
    app.doc = Document::new(p, None);
    app.doc
        .editor
        .apply_edit("Existing name history", |project| {
            project.timeline.tracks[0].clips[0].name = Some("Retained history".into());
            Ok(())
        })
        .unwrap();
    // Explicit Color-only player setup; replacing a Document fixture is not a user Open route.
    app.player.set_project(Arc::new(app.project().clone()));
    app.state.selection = vec![id];
    app.state.playhead = Time(7);
    app.state.timeline.range = Some((Time(1), Time(8)));
    (ctx, app, id)
}
fn request(s: &Session, a: &EditorApp, sequence: u64, time: Time) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(s.document_ref(a)),
        command: Command::Seek {
            time: I64(time.ticks()),
        },
    }
}
fn history(a: &EditorApp) -> (u64, u64, Option<u64>, Option<u64>, bool) {
    (
        a.doc.editor.identity_epoch(),
        a.doc.editor.revision(),
        a.doc.editor.undo_id(),
        a.doc.editor.redo_id(),
        a.doc.is_dirty(),
    )
}
#[test]
fn seek_paused_exact_ticks_endpoints_player_mismatch_retry_and_existing_undo_are_view_only() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (ctx, mut app, id) = fixture();
    let mut s = Session::new(&app, "seek-exact-paused-authority".into()).unwrap();
    let original = app.root_project().clone();
    let old_history = history(&app);
    let selection = app.state.selection.clone();
    let range = app.state.timeline.range;
    assert!(old_history.2.is_some());
    let end = Time::from_millis(2500);
    for (index, time) in [Time::ZERO, Time(1), end].into_iter().enumerate() {
        let req = request(&s, &app, index as u64 + 1, time);
        let result = s.dispatch(&mut app, &ctx, req).result.unwrap();
        assert_eq!(
            result,
            Outcome::Seeked {
                document: s.document_ref(&app),
                time: I64(time.ticks()),
                changed: true
            }
        );
        assert_eq!(app.state.playhead, time);
        assert_eq!(app.player.position(), time);
        assert!(!app.player.is_playing());
        assert_eq!(app.root_project(), &original);
        assert_eq!(history(&app), old_history);
    }
    let req = request(&s, &app, 4, end);
    assert_eq!(
        s.dispatch(&mut app, &ctx, req).result.unwrap(),
        Outcome::Seeked {
            document: s.document_ref(&app),
            time: I64(end.ticks()),
            changed: false
        }
    );
    // Equal state with a different paused player is a real synchronization change.
    app.player.seek(Time(7));
    let retry = request(&s, &app, 5, end);
    let reply = s.dispatch(&mut app, &ctx, retry.clone());
    assert_eq!(
        reply.result,
        Ok(Outcome::Seeked {
            document: s.document_ref(&app),
            time: I64(end.ticks()),
            changed: true
        })
    );
    assert_eq!(app.player.position(), end);
    app.state.playhead = Time(9);
    app.player.seek(Time(9));
    assert_eq!(s.dispatch(&mut app, &ctx, retry), reply);
    assert_eq!(app.state.playhead, Time(9));
    assert_eq!(app.player.position(), Time(9));
    assert_eq!(app.root_project(), &original);
    assert_eq!(history(&app), old_history);
    assert_eq!(app.state.selection, selection);
    assert_eq!(app.state.timeline.range, range);
    assert!(app.doc.editor.path().is_empty());
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project().timeline.clip(id).unwrap().name, None);
    assert_eq!(app.state.playhead, Time(9));
    assert_eq!(app.player.position(), Time(9));
}
#[test]
fn seek_refuses_busy_canvas_stale_locked_and_bad_end_before_changes_and_uses_focused_scope() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (ctx, mut app, id) = fixture();
    let mut s = Session::new(&app, "seek-guarded-paused-authority".into()).unwrap();
    let mut sequence = 1;
    let original = app.root_project().clone();
    let old_history = history(&app);
    let old_playhead = app.state.playhead;
    for reason in 0..4 {
        match reason {
            0 => app.player.play(),
            1 => app.state.preview_time = Some(Time(17)),
            2 => app.state.canvas.region_edit = Some(id),
            3 => {
                app.state.canvas.pan_drag = Some(crate::ui::stage::view::PanDrag {
                    start: egui::Pos2::ZERO,
                    base: [0.0; 2],
                    button: egui::PointerButton::Middle,
                })
            }
            _ => {}
        }
        let req = request(&s, &app, sequence, Time(1));
        sequence += 1;
        assert_eq!(
            s.dispatch(&mut app, &ctx, req).result.unwrap_err().code,
            Code::Busy
        );
        assert_eq!(app.root_project(), &original);
        assert_eq!(history(&app), old_history);
        assert_eq!(app.state.playhead, old_playhead);
        match reason {
            0 => {
                assert!(app.player.is_playing());
                app.player.pause();
            }
            1 => {
                assert_eq!(app.state.preview_time, Some(Time(17)));
                app.state.preview_time = None;
            }
            2 => {
                assert_eq!(app.state.canvas.region_edit, Some(id));
                app.state.canvas.region_edit = None;
            }
            3 => {
                assert!(app.state.canvas.pan_drag.is_some());
                app.state.canvas.pan_drag = None;
            }
            _ => {}
        }
    }
    for time in [Time(-1), Time::from_millis(2500) + Time(1)] {
        let position = app.player.position();
        let req = request(&s, &app, sequence, time);
        sequence += 1;
        assert!(s.dispatch(&mut app, &ctx, req).result.is_err());
        assert_eq!(app.state.playhead, old_playhead);
        assert_eq!(app.player.position(), position);
        assert_eq!(history(&app), old_history);
        assert_eq!(app.root_project(), &original);
    }
    let mut missing = request(&s, &app, sequence, Time::ZERO);
    missing.document = None;
    sequence += 1;
    assert_eq!(
        s.dispatch(&mut app, &ctx, missing).result.unwrap_err().code,
        Code::StaleDocument
    );
    let stale = s.document_ref(&app);
    app.doc.editor.apply_root_untracked(|p| {
        p.timeline.tracks[0].clips[0].start = Time(i64::MAX);
        p.timeline.tracks[0].clips[0].duration = Time(1);
    });
    let mut req = request(&s, &app, sequence, Time::ZERO);
    req.document = Some(stale);
    sequence += 1;
    assert_eq!(
        s.dispatch(&mut app, &ctx, req).result.unwrap_err().code,
        Code::StaleDocument
    );
    let bad = app.root_project().clone();
    let bad_history = history(&app);
    let position = app.player.position();
    let req = request(&s, &app, sequence, Time::ZERO);
    assert_eq!(
        s.dispatch(&mut app, &ctx, req).result.unwrap_err().code,
        Code::InvalidEdit
    );
    assert_eq!(app.root_project(), &bad);
    assert_eq!(history(&app), bad_history);
    assert_eq!(app.state.playhead, old_playhead);
    assert_eq!(app.player.position(), position);
    // A containing Group's root start must never offset a child's local seek clock.
    let mut child = Timeline::with_tracks(1);
    child
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Color([80, 30, 10, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut root = Project::default();
    let group = root
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_millis(5000),
                Time::from_millis(1000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(1000)),
            ),
        )
        .unwrap();
    app.doc = Document::new(root, None);
    assert!(app.doc.editor.focus(vec![group]));
    app.player.pause();
    app.player.set_project(Arc::new(app.project().clone()));
    app.state.playhead = Time::ZERO;
    app.player.seek(Time::ZERO);
    let mut child_session = Session::new(&app, "seek-child-local-authority".into()).unwrap();
    let child_before = app.root_project().clone();
    let child_history = history(&app);
    let req = request(&child_session, &app, 1, Time::from_millis(1000));
    assert!(matches!(
        child_session.dispatch(&mut app, &ctx, req).result,
        Ok(Outcome::Seeked { changed: true, .. })
    ));
    assert_eq!(app.state.playhead, Time::from_millis(1000));
    assert_eq!(app.player.position(), Time::from_millis(1000));
    assert_eq!(app.root_project(), &child_before);
    assert_eq!(history(&app), child_history);
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[0].locked = true);
    let locked = app.root_project().clone();
    let locked_history = history(&app);
    let req = request(&child_session, &app, 2, Time::ZERO);
    assert_eq!(
        child_session
            .dispatch(&mut app, &ctx, req)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    assert_eq!(app.root_project(), &locked);
    assert_eq!(history(&app), locked_history);
    assert_eq!(app.state.playhead, Time::from_millis(1000));
}

#[test]
fn seek_equal_and_changed_refuse_an_open_tutorial_without_closing_its_owner() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (ctx, mut app, _) = fixture();
    app.player.seek(app.state.playhead);
    crate::screenshot_tutorial::open(&mut app);
    assert!(app.screenshot_tutorial.is_open());
    let original = app.root_project().clone();
    let old_history = history(&app);
    let old_time = app.state.playhead;
    let old_player = app.player.position();
    let mut session = Session::new(&app, "seek-tutorial-owner".into()).unwrap();
    for (index, target) in [old_time, Time(1)].into_iter().enumerate() {
        let req = request(&session, &app, index as u64 + 1, target);
        assert_eq!(
            session
                .dispatch(&mut app, &ctx, req)
                .result
                .unwrap_err()
                .code,
            Code::Busy
        );
        assert!(app.screenshot_tutorial.is_open());
        assert_eq!(app.root_project(), &original);
        assert_eq!(history(&app), old_history);
        assert_eq!(app.state.playhead, old_time);
        assert_eq!(app.player.position(), old_player);
    }
}
