//! Deterministic supplied timestamps exercise the real capture timing decisions.
//! No input device, audio file, settings, logger or native stream is accessed.
use super::*;

fn stamp(callback: u64, capture: u64) -> cpal::InputStreamTimestamp {
    cpal::InputStreamTimestamp {
        callback: cpal::StreamInstant::from_millis(callback),
        capture: cpal::StreamInstant::from_millis(capture),
    }
}

fn observed(rate: u32) -> (AudioTimestamps, AudioDiagnostics) {
    let diagnostics = AudioDiagnostics::new(rate, Arc::new(AtomicU64::new(0)));
    (
        AudioTimestamps::with_diagnostics(diagnostics.clone()),
        diagnostics,
    )
}

#[test]
fn ordinary_clock_counts_native_frames_at_multiple_rates_without_restarts() {
    for rate in [44_100, 48_000, 96_000] {
        let frames = rate as usize / 100;
        let (mut timing, diagnostics) = observed(rate);
        let origin = Instant::now() + Duration::from_secs(1);
        for (delivery, capture, expected) in [(0, 90, 0), (13, 100, 10), (22, 110, 20)] {
            let end = timing.end(
                origin + Duration::from_millis(delivery),
                stamp(100 + delivery, capture),
                frames,
                rate,
            );
            assert_eq!(
                end,
                origin + Duration::from_millis(expected),
                "timing remains unchanged at {rate} Hz"
            );
        }
        assert_eq!(
            diagnostics.snapshot(),
            AudioSnapshot {
                sample_rate: rate,
                callbacks: 3,
                callback_frames: 3 * frames as u64,
                queue_dropped_frames: 0,
                provisional_origins: 0,
                chain_starts: 1,
                chain_restarts: 0,
            }
        );
    }
}

#[test]
fn earlier_arrival_counts_actual_provisional_origin_and_existing_chain_restart() {
    let (mut timing, diagnostics) = observed(48_000);
    let origin = Instant::now() + Duration::from_secs(1);
    for (delivery, capture, expected) in [(0, 2_100, 0), (8, 2_110, 8), (19, 2_120, 18)] {
        assert_eq!(
            timing.end(
                origin + Duration::from_millis(delivery),
                stamp(100 + delivery, capture),
                480,
                48_000,
            ),
            origin + Duration::from_millis(expected)
        );
    }
    assert_eq!(
        diagnostics.snapshot(),
        AudioSnapshot {
            sample_rate: 48_000,
            callbacks: 3,
            callback_frames: 1_440,
            queue_dropped_frames: 0,
            provisional_origins: 2,
            chain_starts: 1,
            chain_restarts: 1,
        }
    );
}

#[test]
fn initial_bad_capture_returning_to_normal_time_does_not_invent_a_restart() {
    let (mut timing, diagnostics) = observed(48_000);
    let origin = Instant::now() + Duration::from_secs(1);
    for (delivery, callback, capture, expected) in
        [(0, 100, 2_100, 0), (20, 120, 100, 20), (80, 180, 120, 40)]
    {
        assert_eq!(
            timing.end(
                origin + Duration::from_millis(delivery),
                stamp(callback, capture),
                960,
                48_000,
            ),
            origin + Duration::from_millis(expected)
        );
    }
    let snapshot = diagnostics.snapshot();
    assert_eq!((snapshot.callbacks, snapshot.callback_frames), (3, 2_880));
    assert_eq!(
        (
            snapshot.provisional_origins,
            snapshot.chain_starts,
            snapshot.chain_restarts
        ),
        (1, 1, 0)
    );
}

#[test]
fn credible_short_packet_loss_restarts_chain_without_provisional_origin_or_queue_loss() {
    let (mut timing, diagnostics) = observed(48_000);
    let origin = Instant::now() + Duration::from_secs(1);
    // A 5-ms packet is missing before the third callback. It exceeds the real
    // half-packet tolerance even though it does not exceed the nominal 5-ms cap.
    for (delivery, capture) in [(0, 95), (5, 100), (15, 110)] {
        let now = origin + Duration::from_millis(delivery);
        assert_eq!(
            timing.end(now, stamp(100 + delivery, capture), 240, 48_000),
            now
        );
    }
    assert_eq!(
        diagnostics.snapshot(),
        AudioSnapshot {
            sample_rate: 48_000,
            callbacks: 3,
            callback_frames: 720,
            queue_dropped_frames: 0,
            provisional_origins: 0,
            chain_starts: 1,
            chain_restarts: 1,
        }
    );
}

#[test]
fn large_uncredible_arrival_lag_counts_one_reanchor_but_keeps_following_spacing() {
    let (mut timing, diagnostics) = observed(48_000);
    let origin = Instant::now() + Duration::from_secs(1);
    for (delivery, capture) in [(0, 90), (51, 2_100), (61, 2_110)] {
        let now = origin + Duration::from_millis(delivery);
        assert_eq!(
            timing.end(now, stamp(100 + delivery, capture), 480, 48_000),
            now
        );
    }
    assert_eq!(
        diagnostics.snapshot(),
        AudioSnapshot {
            sample_rate: 48_000,
            callbacks: 3,
            callback_frames: 1_440,
            queue_dropped_frames: 0,
            provisional_origins: 1,
            chain_starts: 1,
            chain_restarts: 1,
        }
    );
}

#[test]
fn queue_overflow_remains_separate_from_clock_corrections_and_disconnection() {
    for rate in [44_100, 48_000] {
        let frames = rate as usize / 100;
        let dropped = Arc::new(AtomicU64::new(0));
        let diagnostics = AudioDiagnostics::new(rate, dropped.clone());
        let mut timing = AudioTimestamps::with_diagnostics(diagnostics.clone());
        let (tx, rx) = bounded(1);
        let origin = Instant::now() + Duration::from_secs(1);
        for delivery in [0, 10] {
            let received = timing.end(
                origin + Duration::from_millis(delivery),
                stamp(100 + delivery, 90 + delivery),
                frames,
                rate,
            );
            enqueue(
                &tx,
                &dropped,
                AudioBlock {
                    samples: vec![0.25; frames * 2],
                    received,
                },
            );
        }
        assert_eq!(rx.len(), 1);
        assert_eq!(rx.recv().unwrap().samples.len(), frames * 2);
        drop(rx);
        let received = timing.end(
            origin + Duration::from_millis(20),
            stamp(120, 110),
            frames,
            rate,
        );
        enqueue(
            &tx,
            &dropped,
            AudioBlock {
                samples: vec![0.0; frames * 2],
                received,
            },
        );
        assert_eq!(
            diagnostics.snapshot(),
            AudioSnapshot {
                sample_rate: rate,
                callbacks: 3,
                callback_frames: 3 * frames as u64,
                queue_dropped_frames: frames as u64,
                provisional_origins: 0,
                chain_starts: 1,
                chain_restarts: 0,
            }
        );
    }
}

#[test]
fn paused_callback_is_observed_even_without_queued_recording_frames() {
    let clock = RecordingClock::start();
    clock.pause();
    let (mut timing, diagnostics) = observed(48_000);
    let now = Instant::now() + Duration::from_secs(1);
    let received = timing.end(now, stamp(100, 90), 480, 48_000);
    assert!(!clock.has_active_range(received - Duration::from_millis(10), received));
    assert_eq!(
        diagnostics.snapshot(),
        AudioSnapshot {
            sample_rate: 48_000,
            callbacks: 1,
            callback_frames: 480,
            queue_dropped_frames: 0,
            provisional_origins: 0,
            chain_starts: 1,
            chain_restarts: 0,
        }
    );
}
