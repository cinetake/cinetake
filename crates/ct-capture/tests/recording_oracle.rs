//! Generated media exercises the exact oracle used by the ignored native test.
//! This integration target is portable and never opens a capture or audio device.

#[path = "recording_oracle/audio.rs"]
mod audio;
#[path = "recording_oracle/fixtures.rs"]
mod fixtures;
#[path = "common/owned_recording.rs"]
mod owned_recording;
#[path = "common/recording_oracle.rs"]
mod recording_oracle;

use ct_model::Time;
use fixtures::{Fault, recording};
use recording_oracle::{Recorded, check};

#[test]
fn common_container_passes_the_native_camera_oracle_without_a_separate_file() {
    for camera_first in [false, true] {
        let files = recording(Fault::None, camera_first);
        let path = files.path();
        let report = check(Recorded {
            path: &path,
            legacy_webcam: None,
            duration: Time::from_seconds(2.0),
        })
        .unwrap();
        assert_eq!(report.stream_index, if camera_first { 0 } else { 1 });
        assert_eq!(report.size, [64, 48]);
        // FFV1's chosen input conversion can round a color by a few values; the
        // role, primary color and time-varying frame identity remain unambiguous.
        for pixel in [report.first_pixel, report.last_pixel] {
            assert!(pixel[2] > 200 && pixel[0] < 40, "camera picture: {pixel:?}");
            assert_eq!(pixel[3], 255);
        }
        assert!((report.first_pixel[1] as i16 - 20).abs() <= 3);
        assert!((report.last_pixel[1] as i16 - 79).abs() <= 3);
        files.clean();
    }
}

#[test]
fn native_oracle_allows_optional_system_audio_without_packets() {
    let files = recording(Fault::EmptySystem, false);
    let path = files.path();
    check(Recorded {
        path: &path,
        legacy_webcam: None,
        duration: Time::from_seconds(2.0),
    })
    .unwrap();
    files.clean();
}

#[test]
fn native_oracle_rejects_missing_empty_late_gapped_or_truncated_camera_sources() {
    for (fault, expected) in [
        (Fault::MissingCamera, "exactly one Webcam"),
        (Fault::MissingMicrophone, "exactly one Microphone"),
        (Fault::EmptyMicrophone, "Microphone stream has no"),
        (Fault::LateCamera, "Webcam starts late"),
        (Fault::CameraGap, "webcam cadence gap"),
        (Fault::EarlyCameraEnd, "screen/webcam ends differ"),
        (Fault::OneCameraPicture, "screen/webcam ends differ"),
    ] {
        let files = recording(fault, false);
        let path = files.path();
        let error = check(Recorded {
            path: &path,
            legacy_webcam: None,
            duration: Time::from_seconds(2.0),
        })
        .unwrap_err();
        assert!(
            error.contains(expected),
            "expected {expected:?}, got {error:?}"
        );
        files.clean();
    }
}

#[test]
fn native_oracle_compares_video_ends_with_the_recording_clock_not_container_duration() {
    let files = recording(Fault::None, false);
    let path = files.path();
    // All streams agree with each other, but the container ended half a second
    // before the stop boundary. Comparing the container duration with itself
    // would accidentally accept this regression after the one-file migration.
    let error = check(Recorded {
        path: &path,
        legacy_webcam: None,
        duration: Time::from_seconds(2.5),
    })
    .unwrap_err();
    assert!(error.contains("recorded duration"), "{error}");
    files.clean();
}

/// Healthy video streams must not conceal microphone audio that stops early.
#[test]
fn native_oracle_rejects_microphone_that_ends_before_the_common_stop() {
    let files = recording(Fault::EarlyMicrophoneEnd, false);
    let path = files.path();
    let info = ct_media::probe(&path).unwrap();
    assert!((info.duration.as_seconds() - 2.0).abs() < 0.001);
    let microphone = info
        .audio
        .iter()
        .find(|stream| stream.title.as_deref() == Some(ct_model::media::stream_title::MICROPHONE))
        .unwrap();
    let mut decoder =
        ct_media::AudioDecoder::open(&path, Some(microphone.index), 48_000, 2).unwrap();
    let mut samples = 0;
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        samples += chunk.samples.len();
        assert!(
            samples <= 48_000 * 2,
            "fixture microphone unexpectedly continues"
        );
    }
    assert_eq!(
        samples,
        48_000 * 2,
        "exactly one second of real decoded PCM"
    );
    drop(decoder);

    // The file duration and both videos are healthy. A metadata-only presence
    // check cannot establish that the microphone reached the stop boundary.
    let error = check(Recorded {
        path: &path,
        legacy_webcam: None,
        duration: Time::from_seconds(2.0),
    })
    .unwrap_err();
    assert!(error.contains("Microphone ends"), "{error}");
    files.clean();
}

#[test]
fn native_oracle_rejects_an_interior_microphone_gap_with_healthy_endpoints() {
    use ct_model::media::stream_title;

    let source = recording(Fault::None, false);
    let damaged = owned_recording::OwnedRecording::new();
    let source_path = source.path();
    let damaged_path = damaged.path();
    let healthy = audio::decode_audio(&source_path, stream_title::MICROPHONE);
    assert_eq!(healthy.frames, 96_000);
    assert!(healthy.maximum_gap <= Time::from_millis(1));
    audio::remove_middle_microphone_packets(&source_path, &damaged_path);

    // These checks establish real missing PCM and a timestamp discontinuity;
    // they do not reuse the oracle's packet-span implementation or container
    // duration as evidence of uninterrupted audio.
    let missing = audio::decode_audio(&damaged_path, stream_title::MICROPHONE);
    assert!((40_000..60_000).contains(&missing.frames), "{missing:?}");
    assert!(missing.frames < healthy.frames);
    assert!(missing.maximum_gap > Time::from_millis(950), "{missing:?}");
    assert!(
        missing.maximum_gap < Time::from_millis(1_050),
        "{missing:?}"
    );
    assert_eq!(missing.first, healthy.first);
    assert!((missing.end - healthy.end).as_seconds().abs() <= 0.001);
    let system = audio::decode_audio(&damaged_path, stream_title::SYSTEM_AUDIO);
    assert_eq!(
        system.frames, 96_000,
        "only microphone packets were removed"
    );
    assert!(system.maximum_gap <= Time::from_millis(1));
    assert!(
        (ct_media::probe(&damaged_path)
            .unwrap()
            .duration
            .as_seconds()
            - 2.0)
            .abs()
            < 0.001
    );

    let error = check(Recorded {
        path: &damaged_path,
        legacy_webcam: None,
        duration: Time::from_seconds(2.0),
    })
    .expect_err("healthy first/last microphone packets must not hide a missing middle second");
    assert!(
        error.contains("Microphone") && error.contains("gap"),
        "{error}"
    );
    damaged.clean();
    source.clean();
}

#[test]
fn native_oracle_accepts_healthy_aac_with_encoder_priming_and_padding() {
    use ct_model::media::stream_title;

    let files = fixtures::recording_with_audio(Fault::None, true, "aac");
    let path = files.path();
    let info = ct_media::probe(&path).unwrap();
    assert_eq!(info.audio.len(), 2);
    assert!(info.audio.iter().all(|stream| stream.codec == "aac"));
    let microphone = audio::decode_audio(&path, stream_title::MICROPHONE);
    // AAC emits 1024-sample frames and can retain encoder priming plus a padded
    // final frame. Decoded timestamps are normalized to this stream's start;
    // the actual oracle must also retain its raw packet-origin checks.
    assert!(
        (96_000..=96_000 + 2 * 1_024).contains(&microphone.frames),
        "{microphone:?}"
    );
    assert!(
        microphone.maximum_gap <= Time::from_millis(1),
        "{microphone:?}"
    );
    assert!(
        microphone.peak > 0.05,
        "decoded microphone contains real signal"
    );
    let report = check(Recorded {
        path: &path,
        legacy_webcam: None,
        duration: Time::from_seconds(2.0),
    })
    .unwrap();
    assert_eq!(report.stream_index, 0);
    assert_eq!(report.size, [64, 48]);
    files.clean();
}
