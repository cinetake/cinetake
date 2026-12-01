//! Reuse the existing held-worker seam; no new fake, inference or model validation.
use super::*;
use crate::automation::{
    protocol::{self, Code, Command as WireCommand, Edit, Outcome, Request, U64},
    session::Session,
};

fn request(
    sequence: u64,
    document: Option<protocol::DocumentRef>,
    command: WireCommand,
) -> Request {
    Request {
        version: protocol::API_VERSION,
        sequence: U64(sequence),
        document,
        command,
    }
}
fn document(
    session: &mut Session,
    app: &mut EditorApp,
    ctx: &Context,
    sequence: u64,
) -> protocol::DocumentRef {
    let reply = session.dispatch(
        app,
        ctx,
        request(
            sequence,
            None,
            WireCommand::Inspect {
                clip_offset: U64(0),
                marker_offset: U64(0),
                limit: 1,
            },
        ),
    );
    match reply.result.unwrap() {
        Outcome::Inspection(info) => info.document,
        other => panic!("expected reference: {other:?}"),
    }
}
#[test]
fn caption_text_busy_and_true_noop_keep_ready_authority_but_changed_text_revokes_it() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (ctx, mut app) = fixture.app();
    let original = app.root_project().clone();
    let old_text = original
        .timeline
        .captions
        .cue(CaptionId(u64::MAX))
        .unwrap()
        .text
        .clone();
    let mut session = Session::new(&app, "caption-text-held-test-token".into()).unwrap();
    let held = begin(&mut app, &ctx);
    let reference = document(&mut session, &mut app, &ctx, 1);
    let before = history(&app);
    let command = |text: String| WireCommand::EditBatch {
        operations: vec![Edit::UpdateCaptionText {
            caption: U64(u64::MAX),
            text,
        }],
    };
    let refused = session.dispatch(
        &mut app,
        &ctx,
        request(
            2,
            Some(reference),
            command("Would change while held".into()),
        ),
    );
    assert_eq!(refused.result.unwrap_err().code, Code::Busy);
    assert!(!held.cancelled.load(Ordering::SeqCst));
    assert!(!held.finished.load(Ordering::SeqCst));
    assert!(app.transcription_review.worker.is_some());
    assert_eq!(history(&app), before);
    ready(&mut app, &ctx, &held, cues());
    assert!(can_apply(&app));
    assert!(held.retired.load(Ordering::SeqCst));
    let accepted = app
        .transcription_review
        .draft
        .as_ref()
        .unwrap()
        .accepted
        .clone();
    let reference = document(&mut session, &mut app, &ctx, 3);
    let ready_history = history(&app);
    let noop = session.dispatch(
        &mut app,
        &ctx,
        request(4, Some(reference.clone()), command(old_text.clone())),
    );
    assert!(matches!(
        noop.result,
        Ok(Outcome::Edited { changed: false, .. })
    ));
    assert_eq!(history(&app), ready_history);
    assert_eq!(app.transcription_review.phase(), Phase::Ready);
    assert!(can_apply(&app));
    assert!(Arc::ptr_eq(
        &accepted,
        &app.transcription_review.draft.as_ref().unwrap().accepted
    ));
    assert!(!held.cancelled.load(Ordering::SeqCst));
    let changed = session.dispatch(
        &mut app,
        &ctx,
        request(
            5,
            Some(reference),
            command("Explicitly changed manual caption".into()),
        ),
    );
    let Outcome::Edited {
        document: after,
        changed: true,
        ..
    } = changed.result.unwrap()
    else {
        panic!("actual caption edit expected");
    };
    assert_eq!(app.transcription_review.phase(), Phase::Stale);
    assert!(app.transcription_review.active.is_none() && app.transcription_review.draft.is_none());
    let after_edit = history(&app);
    assert!(!apply(&mut app, &ctx));
    assert_eq!(history(&app), after_edit);
    let undo = session.dispatch(
        &mut app,
        &ctx,
        request(6, Some(after), WireCommand::Undo {}),
    );
    assert!(matches!(
        undo.result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(app.root_project(), &original);
    let after_undo = history(&app);
    assert!(!apply(&mut app, &ctx));
    assert_eq!(
        history(&app),
        after_undo,
        "Undo cannot revive old recognition"
    );
    assert_eq!(std::fs::read(&fixture.source).unwrap(), fixture.original);
}

#[path = "automation_caption_text/timing.rs"]
mod timing;
