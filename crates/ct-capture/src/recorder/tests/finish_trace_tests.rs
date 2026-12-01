use super::*;
use crate::finish_trace::{Event, Identity, Kind, Phase, Stage, Trace};
use std::sync::mpsc;

#[test]
fn finish_trace_reports_the_actual_blocked_encoder_before_shutdown_returns() {
    let (events_tx, events_rx) = mpsc::channel::<Event>();
    let (release_tx, release_rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let mut recorder = session(move |_| {
            release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            Ok(42)
        });
        let trace = Trace::new(Identity::new(Kind::Stop), move |event| {
            events_tx.send(event).unwrap();
        });
        recorder.shutdown(&trace)
    });
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut before = Vec::new();
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        let Ok(event) = events_rx.recv_timeout(remaining) else {
            break;
        };
        before.push(event);
        if event.stage == Stage::EncoderJoin && event.phase == Phase::Begin {
            break;
        }
    }
    let extra_before_release = events_rx.try_recv();
    // Always release/join, including the deliberately silent baseline.
    let _ = release_tx.send(());
    let result = worker.join();
    let after: Vec<_> = events_rx.try_iter().collect();
    assert_eq!(result.unwrap().unwrap(), 42);
    assert!(
        before.last().is_some_and(|event| {
            event.stage == Stage::EncoderJoin && event.phase == Phase::Begin
        }),
        "the real join must be observable while the encoder is blocked"
    );
    assert!(matches!(
        extra_before_release,
        Err(mpsc::TryRecvError::Empty)
    ));
    assert!(
        after
            .iter()
            .any(|event| { event.stage == Stage::EncoderJoin && event.phase == Phase::Returned })
    );
    assert_eq!(
        after.last().map(|event| (event.stage, event.phase)),
        Some((Stage::Shutdown, Phase::Returned))
    );
    let identity = before[0].operation;
    assert!(
        before
            .iter()
            .chain(&after)
            .all(|event| event.operation == identity)
    );
}

#[test]
fn finish_trace_drop_fallback_keeps_the_explicit_operation_identity() {
    let mut recorder = session(|_| Ok(0));
    assert!(recorder.finish_context.is_none());
    let _ = recorder.finish_trace(Kind::Discard);
    let original = recorder.finish_context.unwrap();
    let _ = recorder.finish_trace(Kind::Drop);
    assert_eq!(recorder.finish_context, Some(original));
    // Ordinary Drop only joins the stand-in and never removes any output path.
    drop(recorder);
}
