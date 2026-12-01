use super::*;

#[test]
fn lost_readiness_receiver_releases_hooks_without_entering_the_message_loop() {
    let case = execute(true, Failure::None, true);
    assert_eq!(case.result, None);
    assert!(
        !case.events.contains(&Event::Pump),
        "unowned worker entered the pump"
    );
    assert_releases(&case, &[Mouse, Keyboard]);
    assert!(!case.routing_before_cleanup);
    assert!(case.disconnected_before_cleanup);
    assert_eq!(
        case.events,
        vec![
            Event::Open(Mouse),
            Event::Open(Keyboard),
            Event::Ack(Ok(fixture::WORKER_ID), true),
            Event::Release(Mouse, case.worker, case.worker),
            Event::Release(Keyboard, case.worker, case.worker),
            Event::End,
        ]
    );
}

#[test]
fn a_worker_panic_after_mouse_install_reports_stopped_after_owned_cleanup() {
    let case = execute(true, Failure::Panic(Keyboard), false);
    assert_eq!(case.result, Some(Err(InputHookError::WorkerStopped)));
    assert_releases(&case, &[Mouse]);
    assert!(!case.routing_before_cleanup);
    assert!(case.disconnected_before_cleanup);
    assert_eq!(
        case.events,
        vec![
            Event::Open(Mouse),
            Event::Open(Keyboard),
            Event::Release(Mouse, case.worker, case.worker),
        ]
    );
}
