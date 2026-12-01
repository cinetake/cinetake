//! A manual animation edit and Undo cannot revive an older caption request.
use super::*;
use crate::ui::captions::commands::Command;

#[test]
fn typewriter_edit_then_undo_refuses_pending_and_ready_caption_results() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for already_ready in [false, true] {
        let fixture = Fixture::new();
        let (ctx, mut app) = fixture.app();
        let before = app.root_project().clone();
        let held = begin(&mut app, &ctx);
        if already_ready {
            ready(&mut app, &ctx, &held, cues());
            assert!(can_apply(&app));
        }
        let id = CaptionId(u64::MAX);
        crate::ui::captions::select(&mut app, Some(id));
        assert!(Command::EnableTypewriter.enabled_for(&app, id));
        Command::EnableTypewriter.execute_for(&mut app, id);
        let changed = app.project().timeline.captions.cue(id).unwrap();
        assert!(changed.typewriter.is_some());
        assert_eq!(changed.fade, before.timeline.captions.cue(id).unwrap().fade);
        assert!(app.doc.editor.undo());
        assert_eq!(app.root_project(), &before);
        let after_undo = history(&app);
        if !already_ready {
            ready(&mut app, &ctx, &held, cues());
        }
        assert!(!apply(&mut app, &ctx));
        assert_eq!(app.transcription_review.phase(), Phase::Stale);
        assert_eq!(history(&app), after_undo);
        assert!(held.retired.load(Ordering::SeqCst));
        assert!(app.transcription_review.worker.is_none());
        assert_eq!(std::fs::read(&fixture.source).unwrap(), fixture.original);
    }
}
