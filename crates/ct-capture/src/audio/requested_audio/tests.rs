//! Explicitly requested startup sources cannot silently disappear.

use std::cell::Cell;

use super::{AudioCaptureError, open_requested_system_audio};

#[test]
fn requested_loopback_open_failure_is_not_success_without_the_requested_track() {
    let calls = Cell::new(0);
    let result = open_requested_system_audio(true, || {
        calls.set(calls.get() + 1);
        Err::<(), _>(AudioCaptureError::Device(
            "injected loopback failure".into(),
        ))
    });
    assert_eq!(calls.get(), 1);
    assert!(matches!(
        result,
        Err(AudioCaptureError::Device(ref detail)) if detail == "injected loopback failure"
    ));
}

#[test]
fn requested_unsupported_loopback_keeps_its_explicit_error_kind() {
    let result = open_requested_system_audio(true, || {
        Err::<(), _>(AudioCaptureError::UnsupportedSystemAudio)
    });
    assert!(matches!(
        result,
        Err(AudioCaptureError::UnsupportedSystemAudio)
    ));
}

#[test]
fn disabled_loopback_never_touches_the_native_opener() {
    let calls = Cell::new(0);
    let result = open_requested_system_audio(false, || {
        calls.set(calls.get() + 1);
        Err::<(), _>(AudioCaptureError::Device("must not be called".into()))
    });
    assert_eq!(calls.get(), 0);
    assert!(matches!(result, Ok(None)));
}

#[test]
fn requested_success_retains_the_opened_source() {
    let calls = Cell::new(0);
    let result = open_requested_system_audio(true, || {
        calls.set(calls.get() + 1);
        Ok::<_, AudioCaptureError>("unique opened source")
    });
    assert_eq!(calls.get(), 1);
    assert_eq!(result.unwrap(), Some("unique opened source"));
}
