use super::*;

#[test]
fn factory_error_releases_the_device_and_publishes_terminal_state() {
    factory_failure("open-error", Failure::OpenError, WebcamError::Disconnected);
}

#[test]
fn factory_panic_releases_the_device_and_publishes_faulty() {
    factory_failure("open-panic", Failure::OpenPanic, WebcamError::Faulty);
}

fn factory_failure(tag: &'static str, failure: Failure, expected: WebcamError) {
    let key = unique_key(tag);
    let factory = Factory::new();
    let mut failed = factory.open(&key, tag, failure, false);
    // Opening may finish before this subscription; both orders must be disconnected
    // by terminal completion. The held-read cases below force an attached subscriber.
    let frames = failed.camera.subscribe();
    let ended = failed.wait_finished();
    let state = failed.camera.state();
    let mut next = factory.open(&key, "next", Failure::None, false);
    let next_opened = next.running();
    let failed_finished = failed.stop_and_wait();
    let next_finished = next.stop_and_wait();

    assert!(ended && failed_finished && next_finished);
    assert_eq!(state, CameraState::Failed(expected));
    while frames.try_recv().is_ok() {}
    assert!(matches!(frames.try_recv(), Err(TryRecvError::Disconnected)));
    assert!(next_opened);
    assert_eq!(factory.attempts(), 2);
    factory.assert_released(1);
}

#[test]
fn read_error_keeps_the_gate_through_source_teardown() {
    read_failure("read-error", Failure::ReadError, WebcamError::Disconnected);
}

#[test]
fn read_panic_keeps_the_gate_through_source_teardown_and_publishes_faulty() {
    read_failure("read-panic", Failure::ReadPanic, WebcamError::Faulty);
}

fn read_failure(tag: &'static str, failure: Failure, expected: WebcamError) {
    let key = unique_key(tag);
    let factory = Factory::new();
    let mut failed = factory.open(&key, tag, failure, true);
    let held = failed.wait_teardown();
    let frames = failed.camera.subscribe();
    let subscriber_attached_before_release = matches!(frames.try_recv(), Err(TryRecvError::Empty));
    let mut next = factory.open(&key, "next", Failure::None, false);
    let early_factory = next.attempted.recv_timeout(WATCHDOG);
    let attempts_while_held = factory.attempts();
    failed.release_teardown();
    let ended = failed.wait_finished();
    let state = failed.camera.state();
    let next_opened = next.running();
    let failed_finished = failed.stop_and_wait();
    let next_finished = next.stop_and_wait();

    assert!(held && ended && failed_finished && next_finished);
    assert!(
        subscriber_attached_before_release,
        "the failure drains an existing subscriber"
    );
    assert_eq!(
        attempts_while_held, 1,
        "unwinding still owns the actual source until Drop finishes"
    );
    assert!(early_factory.is_err());
    assert_eq!(state, CameraState::Failed(expected));
    while frames.try_recv().is_ok() {}
    assert!(matches!(frames.try_recv(), Err(TryRecvError::Disconnected)));
    assert!(next_opened);
    factory.assert_released(2);
}
