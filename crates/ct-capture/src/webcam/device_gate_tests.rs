//! The actual keyed Webcam worker with generated exclusive sources and teardown.

use super::*;
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc;

#[path = "device_gate_tests/failures.rs"]
mod failures;
#[path = "device_gate_tests/fixture.rs"]
mod fixture;
use fixture::{Factory, Failure, WATCHDOG, unique_key};

#[test]
fn same_device_reopens_only_after_the_original_source_drop_finishes() {
    let key = unique_key("ordered");
    let factory = Factory::new();
    let mut first = factory.open(&key, "first", Failure::None, true);
    let held = first.hold_teardown();
    let mut next = factory.open(&key, "next", Failure::None, false);
    let early_factory = next.attempted.recv_timeout(WATCHDOG);
    let attempts_while_held = factory.attempts();
    let pending = !next.finished();
    first.release_teardown();
    let opened = next.running();
    let first_finished = first.stop_and_wait();
    let next_finished = next.stop_and_wait();

    assert!(held && first_finished && next_finished);
    assert_eq!(
        attempts_while_held, 1,
        "a pending reopen must not reach the exclusive factory"
    );
    assert!(early_factory.is_err() && pending);
    assert!(
        opened,
        "the same pending request eventually opens without retry"
    );
    assert_eq!(factory.attempts(), 2);
    factory.assert_released(2);
}

#[test]
fn cancelled_same_device_waiter_exits_before_release_and_never_opens_later() {
    let key = unique_key("cancelled");
    let factory = Factory::new();
    let mut first = factory.open(&key, "first", Failure::None, true);
    let held = first.hold_teardown();
    let mut obsolete = factory.open(&key, "obsolete", Failure::None, false);
    let premature = obsolete.attempted.recv_timeout(WATCHDOG);
    obsolete.request_stop();
    // Observe the actual worker's completion while the old source remains held.
    // A sleep or Opening state alone would not establish cancellation progress.
    let cancelled_before_release = obsolete.wait_finished();
    let attempts_while_held = factory.attempts();
    let cancelled_state = obsolete.camera.state();
    let previous_still_held = factory.drops() == 0;
    first.release_teardown();
    let first_finished = first.stop_and_wait();
    let obsolete_finished = obsolete.stop_and_wait();

    assert!(held && first_finished && obsolete_finished);
    assert!(previous_still_held && premature.is_err());
    assert!(
        cancelled_before_release,
        "a cancelled waiter must not depend on the previous device closing"
    );
    assert_eq!(attempts_while_held, 1);
    assert_eq!(
        factory.attempts(),
        1,
        "release must not resurrect the cancelled opener"
    );
    assert_eq!(cancelled_state, CameraState::Stopped);
    factory.assert_released(1);
}

#[test]
fn replacing_a_pending_selection_opens_only_the_latest_requested_factory() {
    let key = unique_key("latest");
    let factory = Factory::new();
    let mut first = factory.open(&key, "active-old-mode", Failure::None, true);
    let held = first.hold_teardown();
    let mut obsolete = factory.open(&key, "obsolete-mode", Failure::None, false);
    let premature = obsolete.attempted.recv_timeout(WATCHDOG);
    obsolete.request_stop();
    let obsolete_finished_before_release = obsolete.wait_finished();
    let mut wanted = factory.open(&key, "latest-mode", Failure::None, false);
    let early_factory = wanted.attempted.recv_timeout(WATCHDOG);
    let attempts_while_held = factory.attempts();
    let previous_still_held = factory.drops() == 0;
    first.release_teardown();
    let opened = wanted.running();
    let first_finished = first.stop_and_wait();
    let obsolete_finished = obsolete.stop_and_wait();
    let wanted_finished = wanted.stop_and_wait();

    assert!(held && first_finished && obsolete_finished && wanted_finished);
    assert!(previous_still_held && premature.is_err());
    assert!(obsolete_finished_before_release);
    assert_eq!(attempts_while_held, 1);
    assert!(early_factory.is_err() && opened);
    assert_eq!(factory.tags(), ["active-old-mode", "latest-mode"]);
    factory.assert_released(2);
}

#[test]
fn closing_one_device_does_not_block_another_device_factory() {
    let first_factory = Factory::new();
    let other_factory = Factory::new();
    let mut first = first_factory.open(&unique_key("busy-device"), "first", Failure::None, true);
    let held = first.hold_teardown();
    let mut other = other_factory.open(
        &unique_key("independent-device"),
        "other",
        Failure::None,
        false,
    );
    let other_opened_while_held = other.running();
    let old_still_held = first_factory.drops() == 0;
    first.release_teardown();
    let first_finished = first.stop_and_wait();
    let other_finished = other.stop_and_wait();

    assert!(held && first_finished && other_finished);
    assert!(old_still_held && other_opened_while_held);
    first_factory.assert_released(1);
    other_factory.assert_released(1);
}
