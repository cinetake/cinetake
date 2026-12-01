//! Generated drifting device clocks through the real callback timing, mux, lossless
//! encoder and decoder. No device is opened.

use super::*;
use crate::session::SessionMux;
use ct_media::{AudioDecoder, AudioSettings, AudioStream, MediaWriter};

const RATE: u32 = 48_000;
/// One 10-ms shared-mode packet.
const FRAMES: u64 = 480;
const SECONDS: u64 = 12;
const CALLBACK_NS: u64 = 1_000_000_000;
const LATENCY_NS: u64 = 1_500_000;
const AMPLITUDE: f64 = 0.5;

fn tone(frame: u64) -> f32 {
    ((frame as f64 * 440.0 * std::f64::consts::TAU / f64::from(RATE)).sin() * AMPLITUDE) as f32
}

/// The tone's largest change from one frame to the next.
fn tone_slope() -> f32 {
    (AMPLITUDE * 440.0 * std::f64::consts::TAU / f64::from(RATE)) as f32
}

/// True time of source frame `frames` for a device clock off by `ppm`.
fn source_ns(frames: u64, ppm: i64) -> u64 {
    let scaled = u128::from(frames) * 1_000_000_000 * (1_000_000 + ppm) as u128;
    (scaled / (u128::from(RATE) * 1_000_000)) as u64
}

/// Records a drifting tone; returns the decoded left channel and the drift steps.
fn record(ppm: i64, smooth: bool) -> (Vec<f32>, usize) {
    let directory = std::env::temp_dir().join(format!(
        "ct-audio-drift-{}-{ppm}-{smooth}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir(&directory).unwrap();
    let path = directory.join("generated.mka");
    let stream = AudioStream {
        settings: AudioSettings {
            encoder: "pcm_f32le".into(),
            sample_rate: RATE,
            channels: 2,
            bitrate: None,
        },
        title: None,
    };
    let writer = MediaWriter::create_recording(&path, &[], &[stream]).unwrap();
    let mut mux = SessionMux::new(writer, vec![], vec![RATE]);
    let clock = RecordingClock::start();
    let base = Instant::now() + Duration::from_millis(40);
    let mut timestamps = AudioTimestamps::default();
    let mut drift = DriftSmoother::default();
    let mut steps = 0;
    let mut last_received = base;
    for packet in 0..SECONDS * u64::from(RATE) / FRAMES {
        let (from, to) = (packet * FRAMES, (packet + 1) * FRAMES);
        let arrival = source_ns(to, ppm) + LATENCY_NS;
        let received = timestamps.end(
            base + Duration::from_nanos(arrival),
            cpal::InputStreamTimestamp {
                callback: cpal::StreamInstant::from_nanos(CALLBACK_NS + arrival),
                capture: cpal::StreamInstant::from_nanos(CALLBACK_NS + source_ns(from, ppm)),
            },
            FRAMES as usize,
            RATE,
        );
        let step = timestamps.take_drift_step();
        steps += usize::from(step.is_some());
        let mut samples: Vec<f32> = (from..to).flat_map(|f| [tone(f), -tone(f)]).collect();
        if smooth {
            drift.apply(&mut samples, step, RATE);
            drift.remember(&samples);
        }
        mux.captured_audio(0, &clock, &AudioBlock { samples, received })
            .unwrap();
        last_received = received;
    }
    mux.finish(clock.at(last_received).unwrap()).unwrap();
    let mut decoder = AudioDecoder::open(&path, None, RATE, 2).unwrap();
    let mut decoded = Vec::new();
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        decoded.extend(chunk.samples);
    }
    drop(decoder);
    std::fs::remove_dir_all(&directory).unwrap();
    let frames = decoded.as_chunks::<2>().0;
    for frame in frames {
        assert_eq!(frame[0], -frame[1], "both channels share one treatment");
    }
    let left: Vec<f32> = frames.iter().map(|frame| frame[0]).collect();
    // The take starts where its first packet was placed.
    let first = left.iter().position(|&s| s != 0.0).unwrap_or(0);
    (left[first.saturating_sub(1)..].to_vec(), steps)
}

fn largest_step(samples: &[f32]) -> (usize, f32) {
    samples
        .windows(2)
        .enumerate()
        .map(|(at, pair)| (at, (pair[1] - pair[0]).abs()))
        .fold(
            (0, 0.0),
            |best, step| if step.1 > best.1 { step } else { best },
        )
}

#[test]
fn drift_corrections_neither_click_nor_lose_their_correction() {
    // 1000 ppm reaches the 5 ms tolerance every 5 s: a slow and a fast device.
    for ppm in [1_000, -1_000] {
        let (smoothed, steps) = record(ppm, true);
        assert!(steps >= 2, "{ppm} ppm: only {steps} drift corrections");
        let (at, step) = largest_step(&smoothed);
        assert!(
            step <= 2.0 * tone_slope(),
            "{ppm} ppm: a {step} step at frame {at} clicks (the tone moves {})",
            tone_slope()
        );
        // The take still follows the device's real duration, as before.
        let (hard, _) = record(ppm, false);
        assert_eq!(smoothed.len(), hard.len(), "{ppm} ppm");
        let real = source_ns(SECONDS * u64::from(RATE), ppm) * u64::from(RATE) / 1_000_000_000;
        assert!(
            (smoothed.len() as i64 - real as i64).unsigned_abs() <= u64::from(RATE) / 100,
            "{ppm} ppm: {} frames for {real} real ones",
            smoothed.len()
        );
        // Without smoothing the same corrections are audible steps.
        let (_, hard_step) = largest_step(&hard);
        assert!(hard_step > 4.0 * tone_slope(), "{ppm} ppm: {hard_step}");
    }
}

#[test]
fn smoothing_needs_a_drift_step_and_a_previous_queued_block() {
    let block =
        |from: u64| -> Vec<f32> { (from..from + 8).flat_map(|f| [tone(f), -tone(f)]).collect() };
    let mut drift = DriftSmoother::default();
    let mut samples = block(0);
    drift.apply(&mut samples, Some(48), RATE);
    assert_eq!(
        samples,
        block(0),
        "no previous block: nothing to bridge from"
    );
    drift.remember(&samples);
    let mut samples = block(100);
    drift.apply(&mut samples, None, RATE);
    assert_eq!(
        samples,
        block(100),
        "contiguous packets and real losses stay exact"
    );
    drift.forget();
    drift.apply(&mut samples, Some(-4), RATE);
    assert_eq!(
        samples,
        block(100),
        "a block that was not queued breaks continuity"
    );
    // A 2-frame gap is bridged by exactly two frames between both neighbours.
    drift.remember(&[0.0, 0.0, 0.3, -0.3]);
    let mut samples = vec![0.6, -0.6, 0.6, -0.6];
    drift.apply(&mut samples, Some(2), RATE);
    assert_eq!(samples.len(), 8);
    assert!((samples[0] - 0.4).abs() < 1e-6 && (samples[2] - 0.5).abs() < 1e-6);
    assert_eq!(samples[4..], [0.6, -0.6, 0.6, -0.6]);
    // An overlap eases the offset at the joint out over the following frames.
    drift.remember(&[0.2, -0.2]);
    let mut samples = vec![0.9, -0.9, 0.5, -0.5, 0.5, -0.5, 0.5, -0.5];
    drift.apply(&mut samples, Some(-1), RATE);
    assert_eq!(samples[..2], [0.9, -0.9], "the skipped frame is left alone");
    assert!(
        (samples[2] - (0.5 + (0.2 - 0.9))).abs() < 1e-6,
        "{samples:?}"
    );
    assert!(samples[2] < samples[4] && samples[4] < samples[6] && samples[6] < 0.5);
}
