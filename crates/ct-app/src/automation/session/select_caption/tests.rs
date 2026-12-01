//! Current caption identity/view transitions only; no rendering, decoder or output device.
use super::*;
use crate::{document::Document, settings::Settings};
use ct_model::{Clip, ClipId, ClipSource, Group, Project, Time, Timeline};
use std::sync::Arc;

fn fixture() -> (Context, EditorApp, ClipId, ClipId, CaptionId, CaptionId) {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, Settings::default(), None, None);
    let mut p = Project::default();
    let clip = p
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
    let first = p.timeline.captions.add(
        Time::from_millis(100),
        Time::from_millis(400),
        "First root caption".into(),
    );
    let second = p.timeline.captions.add(
        Time::from_millis(900),
        Time::from_millis(1200),
        "Second root caption".into(),
    );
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
    child.captions.add(
        Time::from_millis(100),
        Time::from_millis(800),
        "Only child caption".into(),
    );
    let group = p
        .timeline
        .insert_clip(
            1,
            Clip::new(
                Time::from_millis(5000),
                Time::from_millis(1000),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_millis(1000)),
            ),
        )
        .unwrap();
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
    app.state.selection = vec![clip];
    app.state.playhead = Time(17);
    app.state.timeline.range = Some((Time(1), Time(8)));
    (ctx, app, clip, group, first, second)
}
fn request(s: &Session, a: &EditorApp, sequence: u64, caption: SelectionCaption) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(sequence),
        document: Some(s.document_ref(a)),
        command: Command::SelectCaption { caption },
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
fn caption_selection_uses_ordinary_transition_noop_retry_and_dangling_clear_without_other_state_changes()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (ctx, mut app, clip, _, first, _) = fixture();
    let mut s = Session::new(&app, "caption-selection-view-authority".into()).unwrap();
    let original = app.root_project().clone();
    let old_history = history(&app);
    let clips = app.state.selection.clone();
    let playhead = app.state.playhead;
    let position = app.player.position();
    let range = app.state.timeline.range;
    let settings = serde_json::to_vec(&app.settings).unwrap();
    let original_request = request(&s, &app, 1, SelectionCaption::Id(U64(first.0)));
    let original_reply = s.dispatch(&mut app, &ctx, original_request.clone());
    assert_eq!(
        original_reply.result,
        Ok(Outcome::CaptionSelected {
            document: s.document_ref(&app),
            caption: SelectionCaption::Id(U64(first.0)),
            changed: true
        })
    );
    assert_eq!(app.state.timeline.captions.selected, Some(first));
    let req = request(&s, &app, 2, SelectionCaption::Id(U64(first.0)));
    assert!(matches!(
        s.dispatch(&mut app, &ctx, req).result,
        Ok(Outcome::CaptionSelected { changed: false, .. })
    ));
    crate::ui::captions::select(&mut app, None);
    assert_eq!(s.dispatch(&mut app, &ctx, original_request), original_reply);
    assert_eq!(app.state.timeline.captions.selected, None);
    // Explicit stale UI-state setup: Clear does not need to resolve a missing cue.
    app.state.timeline.captions.selected = Some(CaptionId(u64::MAX));
    let req = request(&s, &app, 3, SelectionCaption::None);
    assert_eq!(
        s.dispatch(&mut app, &ctx, req).result.unwrap(),
        Outcome::CaptionSelected {
            document: s.document_ref(&app),
            caption: SelectionCaption::None,
            changed: true
        }
    );
    assert_eq!(app.state.timeline.captions.selected, None);
    let req = request(&s, &app, 4, SelectionCaption::None);
    assert!(matches!(
        s.dispatch(&mut app, &ctx, req).result,
        Ok(Outcome::CaptionSelected { changed: false, .. })
    ));
    assert_eq!(app.root_project(), &original);
    assert_eq!(history(&app), old_history);
    assert_eq!(app.state.selection, clips);
    assert_eq!(app.state.playhead, playhead);
    assert_eq!(app.player.position(), position);
    assert_eq!(app.state.timeline.range, range);
    assert_eq!(serde_json::to_vec(&app.settings).unwrap(), settings);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project().timeline.clip(clip).unwrap().name, None);
    assert_eq!(app.state.timeline.captions.selected, None);
    assert_eq!(app.state.playhead, playhead);
    assert_eq!(app.player.position(), position);
}
#[test]
fn caption_selection_refuses_bad_identity_and_owned_views_before_noop_and_is_local_stale_locked_owner_guarded()
 {
    if crate::isolated_ui_test::run() {
        return;
    }
    let (ctx, mut app, clip, group, first, second) = fixture();
    let mut s = Session::new(&app, "caption-selection-guard-authority".into()).unwrap();
    let mut sequence = 1;
    for value in [SelectionCaption::Id(U64(0)), SelectionCaption::Id(U64(999))] {
        let before = app.root_project().clone();
        let old_history = history(&app);
        let req = request(&s, &app, sequence, value);
        sequence += 1;
        assert!(s.dispatch(&mut app, &ctx, req).result.is_err());
        assert_eq!(app.state.timeline.captions.selected, None);
        assert_eq!(app.root_project(), &before);
        assert_eq!(history(&app), old_history);
    }
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.captions.cues[1].id = first);
    app.state.timeline.captions.selected = Some(first);
    let duplicate = app.root_project().clone();
    let duplicate_history = history(&app);
    let req = request(&s, &app, sequence, SelectionCaption::Id(U64(first.0)));
    sequence += 1;
    assert_eq!(
        s.dispatch(&mut app, &ctx, req).result.unwrap_err().code,
        Code::InvalidEdit
    );
    assert_eq!(app.state.timeline.captions.selected, Some(first));
    assert_eq!(app.root_project(), &duplicate);
    assert_eq!(history(&app), duplicate_history);
    let req = request(&s, &app, sequence, SelectionCaption::None);
    sequence += 1;
    assert!(matches!(
        s.dispatch(&mut app, &ctx, req).result,
        Ok(Outcome::CaptionSelected { changed: true, .. })
    ));
    assert_eq!(app.state.timeline.captions.selected, None);
    assert_eq!(app.root_project(), &duplicate);
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.captions.cues[1].id = second);
    for preview in [true, false] {
        if preview {
            app.state.preview_time = Some(Time(17));
        } else {
            app.state.canvas.region_edit = Some(clip);
        }
        let before = app.root_project().clone();
        let old_history = history(&app);
        let req = request(&s, &app, sequence, SelectionCaption::None);
        sequence += 1;
        assert_eq!(
            s.dispatch(&mut app, &ctx, req).result.unwrap_err().code,
            Code::Busy
        );
        assert_eq!(app.state.timeline.captions.selected, None);
        assert_eq!(app.root_project(), &before);
        assert_eq!(history(&app), old_history);
        if preview {
            assert_eq!(app.state.preview_time, Some(Time(17)));
            app.state.preview_time = None;
        } else {
            assert_eq!(app.state.canvas.region_edit, Some(clip));
            app.state.canvas.region_edit = None;
        }
    }
    let stale = s.document_ref(&app);
    assert!(app.doc.editor.focus(vec![group]));
    let mut old = request(&s, &app, sequence, SelectionCaption::None);
    old.document = Some(stale);
    sequence += 1;
    assert_eq!(
        s.dispatch(&mut app, &ctx, old).result.unwrap_err().code,
        Code::StaleDocument
    );
    let req = request(&s, &app, sequence, SelectionCaption::Id(U64(second.0)));
    sequence += 1;
    assert_eq!(
        s.dispatch(&mut app, &ctx, req).result.unwrap_err().code,
        Code::NotFound
    );
    let child_id = app.project().timeline.captions.cues[0].id;
    let child = app.root_project().clone();
    let child_history = history(&app);
    let clips = app.state.selection.clone();
    let playhead = app.state.playhead;
    let range = app.state.timeline.range;
    let position = app.player.position();
    let req = request(&s, &app, sequence, SelectionCaption::Id(U64(child_id.0)));
    sequence += 1;
    assert!(matches!(
        s.dispatch(&mut app, &ctx, req).result,
        Ok(Outcome::CaptionSelected { changed: true, .. })
    ));
    assert_eq!(app.state.timeline.captions.selected, Some(child_id));
    assert_eq!(app.root_project(), &child);
    assert_eq!(history(&app), child_history);
    assert_eq!(app.state.selection, clips);
    assert_eq!(app.state.playhead, playhead);
    assert_eq!(app.state.timeline.range, range);
    assert_eq!(app.player.position(), position);
    app.doc
        .editor
        .apply_root_untracked(|p| p.timeline.tracks[1].locked = true);
    let locked = app.root_project().clone();
    let locked_history = history(&app);
    let req = request(&s, &app, sequence, SelectionCaption::Id(U64(child_id.0)));
    sequence += 1;
    assert_eq!(
        s.dispatch(&mut app, &ctx, req).result.unwrap_err().code,
        Code::Locked
    );
    assert_eq!(app.state.timeline.captions.selected, Some(child_id));
    assert_eq!(app.root_project(), &locked);
    assert_eq!(history(&app), locked_history);
    app.doc.editor = app.doc.editor.clone();
    let req = request(&s, &app, sequence, SelectionCaption::None);
    assert_eq!(
        s.dispatch(&mut app, &ctx, req).result.unwrap_err().code,
        Code::WrongDocument
    );
    assert!(s.is_revoked());
    assert_eq!(app.state.timeline.captions.selected, Some(child_id));
    assert_eq!(app.root_project(), &locked);
}
