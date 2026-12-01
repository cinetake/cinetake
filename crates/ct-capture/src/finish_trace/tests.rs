use super::*;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

#[test]
fn blocked_stage_is_visible_before_work_returns() {
    let (events_tx, events_rx) = mpsc::channel();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let trace = Trace::new(Identity::new(Kind::Stop), move |event| {
            events_tx.send(event).unwrap();
        });
        trace.step(Stage::ScreenCapture, || {
            entered_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            47
        })
    });
    let entered = entered_rx.recv_timeout(Duration::from_secs(2));
    let before = events_rx.recv_timeout(Duration::from_secs(2));
    let extra_before_release = events_rx.try_recv();
    // Release and join even when emissions are suppressed in the baseline.
    let _ = release_tx.send(());
    let returned = worker.join();
    let after = events_rx.try_recv();
    assert!(
        entered.is_ok(),
        "the stand-in must be blocked inside the stage"
    );
    assert_eq!(returned.unwrap(), 47);
    let before = before.expect("BEGIN must be observable while the actual stage is still blocked");
    assert_eq!(
        (before.stage, before.phase),
        (Stage::ScreenCapture, Phase::Begin)
    );
    assert!(
        matches!(extra_before_release, Err(mpsc::TryRecvError::Empty)),
        "RETURN must not precede release"
    );
    let after = after.expect("RETURN must follow completion");
    assert_eq!(
        (after.stage, after.phase),
        (Stage::ScreenCapture, Phase::Returned)
    );
    assert_eq!(
        (before.pid, before.operation, before.kind),
        (after.pid, after.operation, after.kind)
    );
    assert!(after.elapsed_ms >= before.elapsed_ms);
}

#[test]
fn returned_value_and_unformattable_error_are_unchanged() {
    struct Error(Arc<()>);
    impl std::fmt::Display for Error {
        fn fmt(&self, _: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            panic!("must not format errors")
        }
    }
    impl std::fmt::Debug for Error {
        fn fmt(&self, _: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            panic!("must not debug errors")
        }
    }
    let trace = Trace::new(Identity::new(Kind::Stop), |_| {});
    let identity = Arc::new(());
    let result: Result<(), Error> = trace.step(Stage::Publication, || Err(Error(identity.clone())));
    match result {
        Err(error) => assert!(Arc::ptr_eq(&identity, &error.0)),
        Ok(()) => panic!("the original error must be preserved"),
    }
    assert_eq!(trace.step(Stage::Hooks, || 18), 18);
}

#[test]
fn nested_shutdown_and_publication_share_ordered_identity() {
    let events = Mutex::new(Vec::new());
    let identity = Identity::new(Kind::Stop);
    let trace = Trace::new(identity, |event| events.lock().unwrap().push(event));
    trace.step(Stage::Operation, || {
        trace.step(Stage::Shutdown, || {
            for stage in [
                Stage::Hooks,
                Stage::AudioHealth,
                Stage::Microphone,
                Stage::SystemAudio,
                Stage::ScreenCapture,
                Stage::EncoderJoin,
                Stage::CursorJoin,
                Stage::Webcam,
            ] {
                trace.step(stage, || {});
            }
        });
        trace.step(Stage::Publication, || {});
    });
    let events = events.into_inner().unwrap();
    let entered: Vec<_> = events
        .iter()
        .filter(|event| event.phase == Phase::Begin)
        .map(|event| event.stage)
        .collect();
    assert_eq!(
        entered,
        [
            Stage::Operation,
            Stage::Shutdown,
            Stage::Hooks,
            Stage::AudioHealth,
            Stage::Microphone,
            Stage::SystemAudio,
            Stage::ScreenCapture,
            Stage::EncoderJoin,
            Stage::CursorJoin,
            Stage::Webcam,
            Stage::Publication
        ]
    );
    assert!(events.iter().all(|event| event.pid == std::process::id()
        && event.operation == identity.operation
        && event.kind == Kind::Stop));
    assert!(
        events
            .windows(2)
            .all(|pair| pair[0].elapsed_ms <= pair[1].elapsed_ms)
    );
    assert_eq!(events.last().unwrap().stage, Stage::Operation);
    assert_eq!(events.last().unwrap().phase, Phase::Returned);
}

#[test]
fn unwinding_is_observed_without_catching_or_formatting_the_payload() {
    let events = Mutex::new(Vec::new());
    let trace = Trace::new(Identity::new(Kind::Discard), |event| {
        events.lock().unwrap().push(event)
    });
    let private_payload = Arc::new(String::from("private-path-or-input-content"));
    let sent = private_payload.clone();
    // The test catches outside the production helper, which must keep unwinding.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        trace.step(Stage::Recycle, || std::panic::panic_any(sent));
    }));
    let payload = result.expect_err("the production helper must not swallow a panic");
    assert!(Arc::ptr_eq(
        payload.downcast_ref::<Arc<String>>().unwrap(),
        &private_payload
    ));
    let events = events.into_inner().unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].phase, Phase::Begin);
    assert_eq!(events[1].phase, Phase::Unwinding);
    assert!(
        events
            .iter()
            .all(|event| !event.line().contains(private_payload.as_str()))
    );
}

#[test]
fn formatter_contains_only_the_fixed_fields_and_typed_names() {
    let identity = Identity::new(Kind::Drop);
    let event = Event {
        pid: identity.pid,
        operation: identity.operation,
        kind: Kind::Drop,
        stage: Stage::DropShutdown,
        phase: Phase::Begin,
        elapsed_ms: 12,
    };
    let line = event.line();
    let fields: Vec<_> = line.split_whitespace().collect();
    assert_eq!(fields.len(), 6);
    assert_eq!(
        fields
            .iter()
            .map(|field| field.split('=').next().unwrap())
            .collect::<Vec<_>>(),
        ["pid", "operation", "kind", "stage", "phase", "elapsed_ms"]
    );
    assert!(line.contains("kind=drop stage=drop_shutdown phase=begin elapsed_ms=12"));
    assert!(!line.contains(['\r', '\n', '/', '\\']));
    assert!(line.len() < 200);
    assert_eq!(Stage::Remove.name(), "remove");
    assert_eq!(Stage::RegistryDiscard.name(), "registry_discard");
    assert_ne!(identity.operation, Identity::new(Kind::Stop).operation);
}
