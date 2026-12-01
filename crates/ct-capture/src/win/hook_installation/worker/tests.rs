//! Actual worker ordering with generated owned handles; no native hook installation.

use super::*;
use InputHookKind::{Keyboard, Mouse};

mod fixture;
mod readiness;

use fixture::{Case, Event, Failure, assert_releases, execute, installed_error};

fn assert_failed(case: &Case, kind: InputHookKind) {
    assert_eq!(case.result, Some(Err(installed_error(kind))));
    assert!(
        !case.routing_before_cleanup,
        "failed routing outlived the worker"
    );
    assert!(case.disconnected_before_cleanup);
    assert!(
        !case.events.contains(&Event::Pump),
        "failed installation entered the pump"
    );
}

#[test]
fn failed_mouse_prevents_readiness_and_any_keyboard_installation() {
    for keys in [false, true] {
        let case = execute(keys, Failure::Install(Mouse), false);
        assert_failed(&case, Mouse);
        assert_releases(&case, &[]);
        assert_eq!(
            case.events,
            vec![
                Event::Open(Mouse),
                Event::Ack(Err(installed_error(Mouse)), false),
                Event::End,
            ]
        );
        assert_eq!(case.last_error, fixture::SAVED_ERROR);
    }
}

#[test]
fn failed_requested_keyboard_releases_mouse_before_error_acknowledgement() {
    let case = execute(true, Failure::Install(Keyboard), false);
    assert_failed(&case, Keyboard);
    assert_releases(&case, &[Mouse]);
    assert_eq!(
        case.events,
        vec![
            Event::Open(Mouse),
            Event::Open(Keyboard),
            Event::Release(Mouse, case.worker, case.worker),
            Event::Ack(Err(installed_error(Keyboard)), false),
            Event::End,
        ]
    );
    // The fake cleanup changes native error state: the original installation
    // code, not this newer value, must already be carried by the typed error.
    assert_eq!(case.last_error, fixture::CLEANUP_ERROR);
}

fn successful(keys: bool) {
    let case = execute(keys, Failure::None, false);
    assert_eq!(case.result, Some(Ok(fixture::WORKER_ID)));
    assert!(
        case.routing_before_cleanup,
        "successful routing belongs to the caller"
    );
    assert!(!case.disconnected_before_cleanup);
    let mut expected = vec![Event::Open(Mouse)];
    if keys {
        expected.push(Event::Open(Keyboard));
    }
    expected.extend([
        Event::Ack(Ok(fixture::WORKER_ID), true),
        Event::Pump,
        Event::Release(Mouse, case.worker, case.worker),
    ]);
    if keys {
        expected.push(Event::Release(Keyboard, case.worker, case.worker));
    }
    expected.push(Event::End);
    assert_eq!(case.events, expected);
    assert_releases(&case, if keys { &[Mouse, Keyboard] } else { &[Mouse] });
}

#[test]
fn successful_mouse_only_skips_keyboard_and_preserves_normal_ownership() {
    successful(false);
}

#[test]
fn successful_requested_hooks_acknowledge_only_after_both_installs() {
    successful(true);
}
