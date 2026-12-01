//! Existing held/Ready authority remains unchanged for no-op timing commands.
use super::*;

fn command(start: Time, end: Time) -> WireCommand {
    WireCommand::EditBatch {
        operations: vec![Edit::UpdateCaptionTiming {
            caption: U64(u64::MAX),
            start: protocol::I64(start.ticks()),
            end: protocol::I64(end.ticks()),
        }],
    }
}

#[test]
fn caption_timing_busy_noop_ready_and_stale_focus_lock_guards_use_existing_authority() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let (ctx, mut app) = fixture.app();
    let original = app.root_project().clone();
    let cue = original.timeline.captions.cue(CaptionId(u64::MAX)).unwrap();
    let mut session = Session::new(&app, "caption-timing-held-token".into()).unwrap();
    let held = begin(&mut app, &ctx);
    let reference = document(&mut session, &mut app, &ctx, 1);
    let before = history(&app);
    let busy = session.dispatch(
        &mut app,
        &ctx,
        request(2, Some(reference), command(cue.start, cue.end)),
    );
    assert_eq!(busy.result.unwrap_err().code, Code::Busy);
    assert!(!held.cancelled.load(Ordering::SeqCst) && !held.finished.load(Ordering::SeqCst));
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
        request(4, Some(reference.clone()), command(cue.start, cue.end)),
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
    let mut stale = reference.clone();
    stale.focus.push(U64(u64::MAX));
    let refused = session.dispatch(
        &mut app,
        &ctx,
        request(5, Some(stale), command(Time::from_millis(100), cue.end)),
    );
    assert_eq!(refused.result.unwrap_err().code, Code::StaleDocument);
    assert_eq!(history(&app), ready_history);
    assert!(can_apply(&app));
    let changed = session.dispatch(
        &mut app,
        &ctx,
        request(6, Some(reference), command(Time::from_millis(100), cue.end)),
    );
    let Outcome::Edited {
        document: after,
        changed: true,
        ..
    } = changed.result.unwrap()
    else {
        panic!("explicit accepted timing change expected");
    };
    assert_eq!(app.transcription_review.phase(), Phase::Stale);
    assert!(app.transcription_review.active.is_none() && app.transcription_review.draft.is_none());
    let changed_history = history(&app);
    assert!(!apply(&mut app, &ctx));
    assert_eq!(history(&app), changed_history);
    let undo = session.dispatch(
        &mut app,
        &ctx,
        request(7, Some(after), WireCommand::Undo {}),
    );
    assert!(matches!(
        undo.result,
        Ok(Outcome::History { changed: true, .. })
    ));
    assert_eq!(app.root_project(), &original);
    let undone = history(&app);
    assert!(!apply(&mut app, &ctx));
    assert_eq!(
        history(&app),
        undone,
        "Undo cannot revive Ready recognition"
    );

    // The existing guard also protects real focus transitions and locked ancestors.
    let (guard_ctx, mut guard_app) = fixture.app();
    let mut group = None;
    guard_app.doc.editor.apply_untracked(|project| {
        let child = project.timeline.clone();
        group = Some(
            project
                .timeline
                .insert_clip(
                    0,
                    Clip::new(
                        Time::from_millis(3000),
                        Time::from_millis(2000),
                        ClipSource::Group(Box::new(ct_model::Group::new(child))),
                        Time::ZERO,
                        Some(Time::from_millis(2000)),
                    ),
                )
                .unwrap(),
        );
    });
    let mut guard = Session::new(&guard_app, "caption-timing-focus-token".into()).unwrap();
    let root_ref = guard.document_ref(&guard_app);
    assert!(guard_app.doc.editor.focus(vec![group.unwrap()]));
    let focused = history(&guard_app);
    assert_eq!(
        guard
            .dispatch(
                &mut guard_app,
                &guard_ctx,
                request(
                    1,
                    Some(root_ref),
                    command(Time::ZERO, Time::from_millis(2000))
                )
            )
            .result
            .unwrap_err()
            .code,
        Code::StaleDocument
    );
    assert_eq!(history(&guard_app), focused);
    guard_app
        .doc
        .editor
        .apply_root_untracked(|project| project.timeline.tracks[0].locked = true);
    let current = guard.document_ref(&guard_app);
    let locked = history(&guard_app);
    assert_eq!(
        guard
            .dispatch(
                &mut guard_app,
                &guard_ctx,
                request(
                    2,
                    Some(current),
                    command(Time::ZERO, Time::from_millis(2000))
                )
            )
            .result
            .unwrap_err()
            .code,
        Code::Locked
    );
    assert_eq!(history(&guard_app), locked);
    guard_app.doc.editor = guard_app.doc.editor.clone();
    let current = guard.document_ref(&guard_app);
    assert_eq!(
        guard
            .dispatch(
                &mut guard_app,
                &guard_ctx,
                request(
                    3,
                    Some(current),
                    command(Time::ZERO, Time::from_millis(2000))
                )
            )
            .result
            .unwrap_err()
            .code,
        Code::WrongDocument
    );
    assert_eq!(history(&guard_app), locked);
    assert_eq!(std::fs::read(&fixture.source).unwrap(), fixture.original);
}
