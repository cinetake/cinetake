//! Exact range view state and refusal-before-write; generated Color metadata, no output device.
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
        .apply_edit("Existing name history", |p| {
            p.timeline.tracks[0].clips[0].name = Some("Retained history".into());
            Ok(())
        })
        .unwrap();
    app.player.set_project(Arc::new(app.project().clone()));
    app.player.seek(Time(9));
    app.state.selection = vec![id];
    app.state.playhead = Time(17);
    app.state.timeline.range = Some((Time(1), Time(8)));
    (ctx, app, id)
}
fn request(s: &Session, a: &EditorApp, sequence: u64, command: Command) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(s.document_ref(a)),
        command,
    }
}
fn set(start: i64, end: i64) -> Command {
    Command::SetRange {
        start: I64(start),
        end: I64(end),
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
fn range_exact_tick_set_noop_retry_and_legacy_clear_change_only_view_range_without_history_or_player_sync()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (ctx, mut app, id) = fixture();
    let mut s = Session::new(&app, "range-exact-view-authority".into()).unwrap();
    let original = app.root_project().clone();
    let old_history = history(&app);
    let selection = app.state.selection.clone();
    let playhead = app.state.playhead;
    let position = app.player.position();
    assert!(old_history.2.is_some());
    let end = Time::from_millis(2500).ticks();
    let req = request(&s, &app, 1, set(1, end));
    assert_eq!(
        s.dispatch(&mut app, &ctx, req).result.unwrap(),
        Outcome::RangeChanged {
            document: s.document_ref(&app),
            range: Some(InspectionRange {
                start: I64(1),
                end: I64(end)
            }),
            changed: true
        }
    );
    assert_eq!(app.state.timeline.range, Some((Time(1), Time(end))));
    let req = request(&s, &app, 2, set(1, end));
    assert!(matches!(
        s.dispatch(&mut app, &ctx, req).result,
        Ok(Outcome::RangeChanged { changed: false, .. })
    ));
    let retry = request(&s, &app, 3, set(2, 3));
    let reply = s.dispatch(&mut app, &ctx, retry.clone());
    assert!(matches!(
        reply.result,
        Ok(Outcome::RangeChanged { changed: true, .. })
    ));
    assert_eq!(app.state.timeline.range, Some((Time(2), Time(3))));
    app.state.timeline.range = Some((Time(5), Time(6)));
    assert_eq!(s.dispatch(&mut app, &ctx, retry), reply);
    assert_eq!(app.state.timeline.range, Some((Time(5), Time(6))));
    app.state.timeline.range = Some((Time(i64::MAX), Time(i64::MIN)));
    let req = request(&s, &app, 4, Command::ClearRange {});
    assert_eq!(
        s.dispatch(&mut app, &ctx, req).result.unwrap(),
        Outcome::RangeChanged {
            document: s.document_ref(&app),
            range: None,
            changed: true
        }
    );
    assert_eq!(app.state.timeline.range, None);
    let req = request(&s, &app, 5, Command::ClearRange {});
    assert!(matches!(
        s.dispatch(&mut app, &ctx, req).result,
        Ok(Outcome::RangeChanged { changed: false, .. })
    ));
    assert_eq!(app.root_project(), &original);
    assert_eq!(history(&app), old_history);
    assert_eq!(app.state.selection, selection);
    assert_eq!(app.state.playhead, playhead);
    assert_eq!(app.player.position(), position);
    assert!(!app.player.is_playing());
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project().timeline.clip(id).unwrap().name, None);
    assert_eq!(app.state.timeline.range, None);
    assert_eq!(app.state.playhead, playhead);
    assert_eq!(app.player.position(), position);
}
#[test]
fn range_refuses_busy_stale_owner_locked_and_bad_end_but_clear_recovers_without_end_validation() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (ctx, mut app, id) = fixture();
    let mut s = Session::new(&app, "range-guarded-view-authority".into()).unwrap();
    let mut sequence = 1;
    let original = app.root_project().clone();
    let old_history = history(&app);
    let old_range = app.state.timeline.range;
    let playhead = app.state.playhead;
    let position = app.player.position();
    for command in [
        set(-1, 10),
        set(10, 10),
        set(20, 10),
        set(0, Time::from_millis(2500).ticks() + 1),
    ] {
        let req = request(&s, &app, sequence, command);
        sequence += 1;
        assert!(s.dispatch(&mut app, &ctx, req).result.is_err());
        assert_eq!(app.state.timeline.range, old_range);
        assert_eq!(app.root_project(), &original);
        assert_eq!(history(&app), old_history);
    }
    for preview in [true, false] {
        if preview {
            app.state.preview_time = Some(Time(17));
        } else {
            app.state.canvas.region_edit = Some(id);
        }
        let req = request(&s, &app, sequence, set(1, 8));
        sequence += 1;
        assert_eq!(
            s.dispatch(&mut app, &ctx, req).result.unwrap_err().code,
            Code::Busy
        );
        let req = request(&s, &app, sequence, Command::ClearRange {});
        sequence += 1;
        assert_eq!(
            s.dispatch(&mut app, &ctx, req).result.unwrap_err().code,
            Code::Busy
        );
        assert_eq!(app.state.timeline.range, old_range);
        assert_eq!(app.root_project(), &original);
        assert_eq!(history(&app), old_history);
        if preview {
            assert_eq!(app.state.preview_time, Some(Time(17)));
            app.state.preview_time = None;
        } else {
            assert_eq!(app.state.canvas.region_edit, Some(id));
            app.state.canvas.region_edit = None;
        }
    }
    app.doc.editor.apply_root_untracked(|p| {
        p.timeline.tracks[0].clips[0].start = Time(i64::MAX);
        p.timeline.tracks[0].clips[0].duration = Time(1);
    });
    let bad = app.root_project().clone();
    let bad_history = history(&app);
    let req = request(&s, &app, sequence, set(1, 8));
    sequence += 1;
    assert_eq!(
        s.dispatch(&mut app, &ctx, req).result.unwrap_err().code,
        Code::InvalidEdit
    );
    assert_eq!(app.state.timeline.range, old_range);
    app.state.timeline.range = Some((Time(99), Time(-7)));
    let req = request(&s, &app, sequence, Command::ClearRange {});
    assert!(matches!(
        s.dispatch(&mut app, &ctx, req).result,
        Ok(Outcome::RangeChanged {
            changed: true,
            range: None,
            ..
        })
    ));
    assert_eq!(app.state.timeline.range, None);
    assert_eq!(app.root_project(), &bad);
    assert_eq!(history(&app), bad_history);
    assert_eq!(app.state.playhead, playhead);
    assert_eq!(app.player.position(), position);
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
    app.state.timeline.range = None;
    let mut scoped = Session::new(&app, "range-child-local-authority".into()).unwrap();
    let req = request(&scoped, &app, 1, set(1, Time::from_millis(1000).ticks()));
    assert!(matches!(
        scoped.dispatch(&mut app, &ctx, req).result,
        Ok(Outcome::RangeChanged { changed: true, .. })
    ));
    assert_eq!(
        app.state.timeline.range,
        Some((Time(1), Time::from_millis(1000)))
    );
    let stale = scoped.document_ref(&app);
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[0].locked = true);
    let locked = app.root_project().clone();
    let locked_history = history(&app);
    let range = app.state.timeline.range;
    let mut req = request(&scoped, &app, 2, Command::ClearRange {});
    req.document = Some(stale);
    assert_eq!(
        scoped
            .dispatch(&mut app, &ctx, req)
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    let req = request(&scoped, &app, 3, Command::ClearRange {});
    assert_eq!(
        scoped
            .dispatch(&mut app, &ctx, req)
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    assert_eq!(app.state.timeline.range, range);
    assert_eq!(app.root_project(), &locked);
    assert_eq!(history(&app), locked_history);
    // Replacement owner with identical saved content cannot inherit approved authority.
    app.doc.editor = app.doc.editor.clone();
    let req = request(&scoped, &app, 4, Command::ClearRange {});
    assert_eq!(
        scoped
            .dispatch(&mut app, &ctx, req)
            .result
            .unwrap_err()
            .code,
        Code::WrongDocument
    );
    assert!(scoped.is_revoked());
    assert_eq!(app.state.timeline.range, range);
    assert_eq!(app.root_project(), &locked);
}
