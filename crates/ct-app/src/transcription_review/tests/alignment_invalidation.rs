//! Existing held P4 backend produces a genuine Ready draft. Ordinary selection
//! hooks would revoke it before E20 can start; this counter witness deliberately
//! bypasses that hook with a public vector write and observes before P4 update.
use super::*;
use crate::alignment_review::tests::p4_hold;

#[test]
fn zero_alignment_retains_held_ready_object_but_changed_move_revokes_before_update() {
    if crate::isolated_ui_test::run() {
        return;
    }
    for lag in [0, 1] {
        let models = Fixture::new();
        p4_hold::with_pair(|app, ctx, ids| {
            app.set_selection(vec![ids[0]]);
            assert!(configure(app, models.model.clone(), models.vad.clone()));
            let held = Arc::new(Held {
                status: Mutex::new(worker::Status::Preparing),
                finished: AtomicBool::new(false),
                cancelled: AtomicBool::new(false),
                retired: AtomicBool::new(false),
            });
            let running = held.clone();
            assert!(start_with(app, ctx, move |request, _| {
                assert_eq!(request.stream, 0);
                assert_eq!(request.crop, Time::ZERO..Time::from_millis(6000));
                assert_eq!(request.clock.start, Time::from_millis(1000));
                Ok(Box::new(Fake(running)))
            }));
            let media_id = app
                .project()
                .timeline
                .clip(ids[0])
                .unwrap()
                .source
                .media_id()
                .unwrap();
            let path = &app.project().media(media_id).unwrap().path;
            let source = worker::SourceSnapshot::capture(path).unwrap();
            *held.status.lock().unwrap() = worker::Status::Ready(Arc::new(worker::Report {
                cues: vec![Cue {
                    start: Time::from_millis(1250),
                    end: Time::from_millis(1750),
                    text: "Held ready text".into(),
                }],
                source,
                analysis: None,
            }));
            held.finished.store(true, Ordering::SeqCst);
            update(app, ctx);
            assert!(held.retired.load(Ordering::SeqCst));
            assert!(can_apply(app));
            assert_eq!(app.transcription_review.phase(), Phase::Ready);
            let accepted = Arc::clone(&app.transcription_review.draft.as_ref().unwrap().accepted);
            // Intentional unobserved direct mutation, not a supported UI coexistence.
            // E20's core is tested before either controller gets another update.
            app.state.selection = ids.to_vec();
            assert!(app.transcription_review.active.is_some());
            assert!(app.transcription_review.draft.is_some());
            let changed = p4_hold::apply_literal(app, ids, lag);
            assert_eq!(changed, lag != 0);
            if changed {
                assert_eq!(app.transcription_review.phase(), Phase::Stale);
                assert!(app.transcription_review.active.is_none());
                assert!(app.transcription_review.draft.is_none());
            } else {
                assert_eq!(app.transcription_review.phase(), Phase::Ready);
                assert!(app.transcription_review.active.is_some());
                let draft = app.transcription_review.draft.as_ref().unwrap();
                assert!(Arc::ptr_eq(&accepted, &draft.accepted));
                assert_eq!(draft.rows.len(), 1);
                assert_eq!(draft.rows[0].cue.text, "Held ready text");
            }
            assert!(app.transcription_review.worker.is_none());
        });
    }
}
