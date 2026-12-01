//! Generated PCM only; the faulty baseline is limited to a two-second clock jump.

use super::*;
use crate::session::SessionMux;
use ct_media::{AudioDecoder, AudioSettings, AudioStream, MediaWriter};
use ct_model::Time;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn future_device_time_cannot_extend_the_muxed_microphone_past_stop() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory =
        std::env::temp_dir().join(format!("ct-audio-clock-{}-{nonce}", std::process::id()));
    std::fs::create_dir(&directory).unwrap();
    let path = directory.join("generated.mka");
    let streams: Vec<_> = ["microphone", "system"]
        .into_iter()
        .map(|name| AudioStream {
            settings: AudioSettings {
                encoder: "pcm_f32le".into(),
                sample_rate: 48_000,
                channels: 2,
                bitrate: None,
            },
            title: Some(name.into()),
        })
        .collect();
    let writer = MediaWriter::create_recording(&path, &[], &streams).unwrap();
    let mut mux = SessionMux::new(writer, vec![], vec![48_000, 48_000]);
    let clock = RecordingClock::start();
    // Virtual receipt/Stop boundaries avoid depending on scheduler timing.
    let receipt = Instant::now() + Duration::from_millis(40);
    let end = clock.at(receipt).unwrap() + Time::from_millis(20);
    let mut timestamps = AudioTimestamps::default();
    let received = timestamps.end(
        receipt,
        cpal::InputStreamTimestamp {
            callback: cpal::StreamInstant::from_millis(100),
            capture: cpal::StreamInstant::from_millis(2_100),
        },
        960,
        48_000,
    );
    for (index, at) in [received, receipt].into_iter().enumerate() {
        mux.captured_audio(
            index,
            &clock,
            &AudioBlock {
                samples: vec![0.25; 960 * 2],
                received: at,
            },
        )
        .unwrap();
    }
    mux.finish(end).unwrap();
    let info = ct_media::probe(&path).unwrap();
    let mut decoded = Vec::new();
    for stream in &info.audio {
        let mut decoder = AudioDecoder::open(&path, Some(stream.index), 48_000, 2).unwrap();
        let mut samples = Vec::new();
        while let Some(chunk) = decoder.next_chunk().unwrap() {
            samples.extend(chunk.samples);
        }
        decoded.push(samples);
    }
    // Close and remove the exclusively created fixture before baseline assertions.
    std::fs::remove_file(&path).unwrap();
    std::fs::remove_dir(&directory).unwrap();
    assert_eq!(decoded.len(), 2);
    let expected = end.to_samples(48_000) as usize * 2;
    assert_eq!(
        decoded[1].len(),
        expected,
        "ordinary source remains a control"
    );
    assert_eq!(
        decoded[0].len(),
        expected,
        "bad device time extended the recording"
    );
    assert!(decoded.iter().all(|samples| samples.contains(&0.25)));
}

#[test]
fn initial_bad_callback_origin_keeps_device_spacing_despite_late_delivery() {
    let now = Instant::now();
    let mut timestamps = AudioTimestamps::default();
    for (index, delivered_ms) in [0, 50, 51, 52].into_iter().enumerate() {
        let expected = now + Duration::from_millis(index as u64 * 10);
        let actual = timestamps.end(
            now + Duration::from_millis(delivered_ms),
            cpal::InputStreamTimestamp {
                callback: cpal::StreamInstant::from_millis(delivered_ms),
                capture: cpal::StreamInstant::from_millis(311_800_000 + index as u64 * 10),
            },
            480,
            48_000,
        );
        assert_eq!(
            actual, expected,
            "device samples moved with callback delivery"
        );
    }
}

#[test]
fn isolated_first_capture_fault_can_return_to_the_normal_clock() {
    let now = Instant::now();
    let mut timestamps = AudioTimestamps::default();
    for (delivered, callback, capture, expected) in
        [(0, 100, 2_100, 0), (20, 120, 100, 20), (80, 180, 120, 40)]
    {
        assert_eq!(
            timestamps.end(
                now + Duration::from_millis(delivered),
                cpal::InputStreamTimestamp {
                    callback: cpal::StreamInstant::from_millis(callback),
                    capture: cpal::StreamInstant::from_millis(capture),
                },
                960,
                48_000,
            ),
            now + Duration::from_millis(expected)
        );
    }
}

#[test]
fn initial_bad_origin_does_not_insert_gaps_or_trim_contiguous_pcm() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory =
        std::env::temp_dir().join(format!("ct-audio-anchor-{}-{nonce}", std::process::id()));
    std::fs::create_dir(&directory).unwrap();
    let path = directory.join("generated.mka");
    let stream = AudioStream {
        settings: AudioSettings {
            encoder: "pcm_f32le".into(),
            sample_rate: 48_000,
            channels: 2,
            bitrate: None,
        },
        title: Some("generated microphone".into()),
    };
    let writer = MediaWriter::create_recording(&path, &[], &[stream]).unwrap();
    let mut mux = SessionMux::new(writer, vec![], vec![48_000]);
    let clock = RecordingClock::start();
    let first_receipt = Instant::now() + Duration::from_millis(40);
    let end = clock.at(first_receipt + Duration::from_millis(70)).unwrap();
    let prefix = clock
        .at(first_receipt - Duration::from_millis(10))
        .unwrap()
        .to_samples(48_000) as usize
        * 2;
    let mut expected = vec![0.0; end.to_samples(48_000) as usize * 2];
    let mut timestamps = AudioTimestamps::default();
    for (index, delivered_ms) in [0, 50, 51, 52].into_iter().enumerate() {
        let value = (index + 1) as f32 / 8.0;
        expected[prefix + index * 960..prefix + (index + 1) * 960].fill(value);
        let received = timestamps.end(
            first_receipt + Duration::from_millis(delivered_ms),
            cpal::InputStreamTimestamp {
                callback: cpal::StreamInstant::from_millis(100 + delivered_ms),
                // Even a pre-boundary-fix run creates only a two-second gap.
                capture: cpal::StreamInstant::from_millis(2_100 + index as u64 * 10),
            },
            480,
            48_000,
        );
        mux.captured_audio(
            0,
            &clock,
            &AudioBlock {
                samples: vec![value; 960],
                received,
            },
        )
        .unwrap();
    }
    mux.finish(end).unwrap();
    let mut decoder = AudioDecoder::open(&path, None, 48_000, 2).unwrap();
    let mut actual = Vec::new();
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        actual.extend(chunk.samples);
    }
    drop(decoder);
    std::fs::remove_file(&path).unwrap();
    std::fs::remove_dir(&directory).unwrap();
    assert_eq!(actual.len(), expected.len());
    let mismatch = actual
        .iter()
        .zip(&expected)
        .position(|(actual, expected)| actual != expected);
    assert!(
        mismatch.is_none(),
        "generated PCM lost continuity at scalar sample {mismatch:?}"
    );
}
