//! Explicit source faults differ from a healthy finite producer's normal EOF.

#[path = "audio_source_failure/fixture.rs"]
mod fixture;
#[path = "common/owned_recording.rs"]
mod owned_recording;

use ct_capture::audio::AudioCaptureError;
use fixture::{ERROR, assert_pcm, source, wait_until};

#[test]
fn explicit_source_error_is_observed_while_the_producer_stays_connected() {
    let (owned, recorder, sender, health, _) = source(true);
    assert!(!recorder.has_failed());
    health.report(AudioCaptureError::Device(ERROR.into()));
    assert!(
        matches!(
            recorder.source_health().failure(),
            Some(AudioCaptureError::Device(message)) if message == ERROR
        ),
        "the injected source and recorder must share the same health signal"
    );
    // Keep sender alive: this proves an explicit error signal, not graceful EOF.
    let observed = wait_until(|| recorder.has_failed());
    let result = recorder.stop();
    drop(sender);
    owned.clean();
    assert!(
        observed,
        "an explicit device failure stayed invisible with a live channel"
    );
    assert!(
        result.is_err(),
        "device failure was reported as successful narration"
    );
}

#[test]
fn source_failure_finishes_queued_pcm_and_preserves_a_playable_partial_take() {
    let (owned, recorder, sender, health, expected) = source(true);
    let path = recorder.output().to_owned();
    health.report(AudioCaptureError::Device(ERROR.into()));
    let result = recorder.stop();
    drop(sender);
    assert_pcm(&path, &expected);
    if let Err(ct_capture::VoiceError::Interrupted { recording, error }) = &result {
        assert_eq!(recording.path, path);
        assert_eq!(
            recording.duration,
            ct_model::Time::from_samples(expected.len() as i64 / 2, 48_000)
        );
        assert!(matches!(error, AudioCaptureError::Device(detail) if detail == ERROR));
    } else {
        panic!("a finalized nonempty source failure must carry the playable take: {result:?}");
    }
    let error = result.err().map(|error| error.to_string());
    owned.clean();
    assert!(
        error.as_deref().is_some_and(|error| error.contains(ERROR)),
        "the explicit source error must survive finishing the partial file: {error:?}"
    );
}

#[test]
fn source_error_before_any_audio_removes_only_its_owned_empty_take() {
    let (owned, recorder, sender, health, _) = source(false);
    let path = recorder.output().to_owned();
    health.report(AudioCaptureError::Device(ERROR.into()));
    let result = recorder.stop();
    drop(sender);
    let error = result.err().map(|error| error.to_string());
    let retained_empty_file = path.exists();
    owned.clean();
    assert!(
        !retained_empty_file,
        "a header-only failed take is not useful recovery data"
    );
    assert!(
        error.as_deref().is_some_and(|error| error.contains(ERROR)),
        "a real source error must not become an ordinary empty take: {error:?}"
    );
}

#[test]
fn healthy_finite_producer_eof_remains_successful() {
    let (owned, recorder, sender, _health, expected) = source(true);
    let path = recorder.output().to_owned();
    drop(sender);
    assert!(
        wait_until(|| recorder.has_failed()),
        "finite source encoder did not finish"
    );
    let recording = recorder.stop().unwrap();
    assert_eq!(recording.path, path);
    assert_pcm(&path, &expected);
    owned.clean();
}

#[test]
fn explicit_stop_with_a_healthy_connected_source_stays_successful() {
    let (owned, recorder, sender, _health, expected) = source(true);
    let path = recorder.output().to_owned();
    let recording = recorder.stop().unwrap();
    drop(sender);
    assert_eq!(recording.path, path);
    assert_pcm(&path, &expected);
    owned.clean();
}
