use super::*;

#[test]
fn clones_retain_the_first_explicit_fatal_error() {
    let health = AudioHealth::default();
    let observer = health.clone();
    assert!(observer.failure().is_none());
    health.report(AudioCaptureError::NotFound("first missing source".into()));
    observer.report(AudioCaptureError::Device("secondary failure".into()));
    assert!(matches!(
        health.failure(),
        Some(AudioCaptureError::NotFound(name)) if name == "first missing source"
    ));
    assert!(matches!(
        observer.failure(),
        Some(AudioCaptureError::NotFound(name)) if name == "first missing source"
    ));
    assert!(AudioHealth::default().failure().is_none());
}

#[test]
fn continuing_cpal_notifications_do_not_become_fatal() {
    for kind in [
        cpal::ErrorKind::Xrun,
        cpal::ErrorKind::DeviceChanged,
        cpal::ErrorKind::RealtimeDenied,
    ] {
        let health = AudioHealth::default();
        health.report_cpal(&cpal::Error::with_message(kind, "continuing notification"));
        assert!(
            health.failure().is_none(),
            "notification was fatal: {kind:?}"
        );
        health.report(AudioCaptureError::Device("later actual failure".into()));
        health.report_cpal(&cpal::Error::new(kind));
        assert!(matches!(
            health.failure(),
            Some(AudioCaptureError::Device(message)) if message == "later actual failure"
        ));
    }
}

#[test]
fn other_cpal_failures_retain_category_and_backend_diagnostic() {
    use cpal::ErrorKind;
    for kind in [
        ErrorKind::DeviceBusy,
        ErrorKind::DeviceNotAvailable,
        ErrorKind::HostUnavailable,
        ErrorKind::InvalidInput,
        ErrorKind::PermissionDenied,
        ErrorKind::ResourceExhausted,
        ErrorKind::StreamInvalidated,
        ErrorKind::UnsupportedConfig,
        ErrorKind::UnsupportedOperation,
        ErrorKind::BackendError,
        ErrorKind::Other,
    ] {
        let health = AudioHealth::default();
        health.report_cpal(&cpal::Error::with_message(kind, "owned backend diagnostic"));
        let message = health
            .failure()
            .expect("source failure was omitted")
            .to_string();
        assert!(message.contains(&format!("{kind:?}")), "{message}");
        assert!(message.contains("owned backend diagnostic"), "{message}");
    }
}

#[test]
fn closing_retains_a_preexisting_failure_and_ignores_later_reports() {
    let health = AudioHealth::default();
    health.report(AudioCaptureError::Device("failure before close".into()));
    let observer = health.clone();
    observer.begin_closing();
    health.report_cpal(&cpal::Error::with_message(
        cpal::ErrorKind::DeviceNotAvailable,
        "teardown callback",
    ));
    health.begin_closing();
    assert!(matches!(
        observer.failure(),
        Some(AudioCaptureError::Device(message)) if message == "failure before close"
    ));
}

#[test]
fn intentional_closing_cannot_create_a_new_failure() {
    let health = AudioHealth::default();
    let callback = health.clone();
    health.begin_closing();
    callback.report(AudioCaptureError::Device("teardown only".into()));
    callback.report_cpal(&cpal::Error::new(cpal::ErrorKind::StreamInvalidated));
    assert!(health.failure().is_none());
}
