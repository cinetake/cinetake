use super::*;

fn running() -> Recorder {
    session(|stop| {
        while !stop.load(Ordering::Acquire) {
            std::thread::yield_now();
        }
        Ok(42)
    })
}

fn failed_source() -> AudioHealth {
    let health = AudioHealth::default();
    health.report(AudioCaptureError::Device(
        "requested source disconnected".into(),
    ));
    health
}

#[test]
fn each_audio_source_fault_is_visible_before_the_encoder_stops() {
    for index in 0..2 {
        let mut recorder = running();
        let health = AudioHealth::default();
        recorder.audio_health[index] = Some(health.clone());
        assert!(!recorder.has_failed());
        health.report(AudioCaptureError::Device(
            "requested source disconnected".into(),
        ));
        let detected = recorder.has_failed();
        let result = recorder.stop();
        assert!(
            detected,
            "source {index} failed while its encoder kept waiting"
        );
        assert!(
            matches!(result, Err(RecorderError::Interrupted { frames: 42, error })
            if matches!(*error, RecorderError::Audio(AudioCaptureError::Device(ref detail))
                if detail == "requested source disconnected"))
        );
    }
}

#[test]
fn audio_failure_is_retained_after_all_pending_frames_finish() {
    let mut recorder = running();
    recorder.audio_health[1] = Some(failed_source());
    let result = recorder.stop();
    assert!(
        matches!(result, Err(RecorderError::Interrupted { frames: 42, error })
        if matches!(*error, RecorderError::Audio(_)))
    );
}

#[test]
fn encoder_and_screen_errors_keep_precedence_over_audio_failure() {
    let mut recorder = session(|_| encoding_result(7, Err(disk_full()), Ok(())));
    recorder.audio_health[0] = Some(failed_source());
    assert!(
        matches!(recorder.stop(), Err(RecorderError::Interrupted { frames: 7, error })
        if matches!(*error, RecorderError::Io(_)))
    );
    let mut recorder = running();
    recorder.grabber = ScreenGrabber::ended(Some("screen lost"));
    recorder.audio_health[1] = Some(failed_source());
    assert!(
        matches!(recorder.stop(), Err(RecorderError::Interrupted { frames: 42, error })
        if matches!(*error, RecorderError::Capture(ref detail) if detail.contains("screen lost")))
    );
}

/// A generated stream in place of a native one; no audio endpoint is opened.
struct GeneratedStream;

impl crate::audio::follow::Capture for GeneratedStream {
    fn play(&self) -> Result<(), AudioCaptureError> {
        Ok(())
    }
}

#[test]
fn a_default_device_switch_keeps_the_recording_running() {
    for index in 0..2 {
        let mut recorder = running();
        let health = AudioHealth::default();
        recorder.audio_health[index] = Some(health.clone());
        let rerouters = Arc::new(Mutex::new(Vec::new()));
        let kept = rerouters.clone();
        let follower = crate::audio::follow::Follower::start(health.clone(), move |rerouter| {
            kept.lock().unwrap().push(rerouter);
            Ok(GeneratedStream)
        })
        .unwrap();
        let first = rerouters.lock().unwrap()[0].clone();
        // What WASAPI reports when the default headset is unplugged while another
        // device becomes default: the stream stays bound to the former device, so
        // the default change (StreamInvalidated) and the failed buffer read of the
        // removed device (DeviceNotAvailable) both arrive, in either order.
        let mut lost = [
            cpal::ErrorKind::StreamInvalidated,
            cpal::ErrorKind::DeviceNotAvailable,
        ];
        if index == 1 {
            lost.reverse();
        }
        for kind in lost {
            crate::audio::on_stream_error(&cpal::Error::new(kind), &health, Some(&first));
            assert!(
                !recorder.has_failed(),
                "source {index}: {kind:?} of the unplugged default ended the recording"
            );
        }
        assert!(eventually(|| rerouters.lock().unwrap().len() == 2));
        assert!(
            !recorder.has_failed(),
            "source {index}: a default device switch ended the recording"
        );
        drop(follower);
        assert_eq!(recorder.stop().unwrap().frames, 42);
    }
}

#[test]
fn healthy_sources_close_without_a_new_error() {
    let mut recorder = running();
    let health = AudioHealth::default();
    recorder.audio_health[0] = Some(health.clone());
    assert_eq!(recorder.stop().unwrap().frames, 42);
    health.report(AudioCaptureError::Device("teardown only".into()));
    assert!(
        health.failure().is_none(),
        "intentional source teardown was not marked"
    );
}
