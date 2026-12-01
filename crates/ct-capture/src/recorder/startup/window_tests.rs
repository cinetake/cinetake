//! Injected readiness and opener only; no native windows or recording devices.
use super::*;
use crate::win::window_target::WindowTargetError;
use crate::{CaptureSource, RecorderError};
use std::cell::Cell;

#[test]
fn missing_window_never_reaches_the_native_opener() {
    rejected(WindowTargetError::Missing);
}

#[test]
fn minimized_window_never_reaches_the_native_opener() {
    rejected(WindowTargetError::Minimized);
}

fn rejected(reason: WindowTargetError) {
    let opened = Cell::new(false);
    let result = with_window_check(
        &CaptureSource::Window(202),
        |handle| {
            assert_eq!(handle, 202);
            Err(reason)
        },
        || {
            opened.set(true);
            Ok(17)
        },
    );
    assert!(matches!(result, Err(RecorderError::WindowTarget(actual)) if actual == reason));
    assert!(!opened.get());
}

#[test]
fn restored_window_is_rechecked_and_opens_once() {
    let source = CaptureSource::Window(202);
    let opened = Cell::new(0);
    let result = with_window_check(
        &source,
        |_| Err(WindowTargetError::Minimized),
        || {
            opened.set(opened.get() + 1);
            Ok(17)
        },
    );
    assert!(matches!(
        result,
        Err(RecorderError::WindowTarget(WindowTargetError::Minimized))
    ));
    let result = with_window_check(
        &source,
        |_| Ok(()),
        || {
            opened.set(opened.get() + 1);
            Ok(23)
        },
    );
    assert_eq!(result.unwrap(), 23);
    assert_eq!(opened.get(), 1);
}

#[test]
fn display_does_not_probe_a_window_and_preserves_the_openers_error() {
    let result: Result<(), RecorderError> = with_window_check(
        &CaptureSource::Monitor(1),
        |_| panic!("a display is not a window"),
        || Err(RecorderError::NoFrames),
    );
    assert!(matches!(result, Err(RecorderError::NoFrames)));
}
