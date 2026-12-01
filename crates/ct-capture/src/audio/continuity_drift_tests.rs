//! Clock-only controls: virtual receipts, no media files or capture devices.
use super::*;

const CALLBACK_NS: u64 = 1_000_000_000;
const AHEAD_NS: u64 = 3_600_000_000_000;
const LATENCY_NS: [u64; 4] = [800_000, 200_000, 650_000, 100_000];
const SECONDS: u64 = 120;

#[derive(Debug, Default)]
struct Drift {
    offset: Duration,
    step: Duration,
    total: Duration,
    corrections: usize,
}

fn distance(a: Instant, b: Instant) -> Duration {
    a.saturating_duration_since(b)
        .max(b.saturating_duration_since(a))
}

fn source_ns(frames: u64, rate: u32, ppm: i64) -> u64 {
    // An independent rational source clock, without packet-by-packet rounding.
    let scaled = u128::from(frames) * 1_000_000_000 * (1_000_000 + ppm) as u128;
    (scaled / (u128::from(rate) * 1_000_000)) as u64
}

fn latency(index: usize, rate: u32) -> u64 {
    // Keep all virtual callbacks chronological even for 128 frames at 96 kHz.
    LATENCY_NS[index % LATENCY_NS.len()] * 48_000 / u64::from(rate.max(48_000))
}

fn check(rate: u32, sizes: &[usize], ppm: i64, ahead: u64, delay: u64) {
    let base = Instant::now();
    let mut timestamps = AudioTimestamps::default();
    let mut drift = Drift::default();
    let mut previous = None;
    let mut previous_arrival = None;
    let mut source_at = 0;
    let mut index = 0;
    // Finish the last whole packet; a shortened drain packet would introduce a
    // new packet size, unrelated to the controlled patterns under examination.
    while source_at < u64::from(rate) * SECONDS {
        let frames = sizes[index % sizes.len()];
        let source_end = source_at + frames as u64;
        let truth_ns = source_ns(source_end, rate, ppm);
        let arrival_ns = truth_ns + delay + latency(index, rate);
        assert!(
            previous_arrival.is_none_or(|previous| arrival_ns > previous),
            "invalid fixture: nonchronological arrival at packet {index}"
        );
        previous_arrival = Some(arrival_ns);
        let receipt = base + Duration::from_nanos(arrival_ns);
        let end = timestamps.end(
            receipt,
            cpal::InputStreamTimestamp {
                callback: cpal::StreamInstant::from_nanos(CALLBACK_NS + arrival_ns),
                capture: cpal::StreamInstant::from_nanos(
                    CALLBACK_NS + source_ns(source_at, rate, ppm) + ahead,
                ),
            },
            frames,
            rate,
        );
        assert!(end <= receipt, "packet {index} ends after its receipt");
        drift.offset = drift
            .offset
            .max(distance(end, base + Duration::from_nanos(truth_ns)));
        if let Some(previous) = previous {
            let nominal = Duration::from_secs_f64(frames as f64 / f64::from(rate));
            let step = distance(end, previous + nominal);
            if !step.is_zero() {
                drift.corrections += 1;
                drift.step = drift.step.max(step);
                drift.total += step;
            }
        }
        previous = Some(end);
        source_at = source_end;
        index += 1;
    }
    let true_drift = Duration::from_nanos(
        source_ns(source_at, rate, ppm).abs_diff(source_ns(source_at, rate, 0)),
    );
    // Earlier receipts can prove this much of the first provisional origin late.
    let proven_origin = Duration::from_nanos(latency(0, rate) - latency(3, rate));
    // Allow nanosecond rounding and the nominal duration of a drifted packet.
    // At these rates/sizes even the latter differs by less than 3 microseconds.
    let rounding = Duration::from_millis(1);
    assert!(
        drift.offset <= DEVICE_TOLERANCE + Duration::from_nanos(latency(0, rate))
            && drift.step <= DEVICE_TOLERANCE + Duration::from_micros(5)
            && drift.total <= true_drift + proven_origin + rounding,
        "{rate} Hz, packets {sizes:?}, {ppm} ppm, ahead {ahead}, delay {delay}: {drift:?}; true drift {true_drift:?}, proven origin {proven_origin:?}"
    );
}

fn matrix(rate: u32, sizes: &[usize]) {
    for ppm in [-100, 100] {
        // Credible time, delayed but credible delivery, provisional ahead origin.
        for (ahead, delay) in [(0, 0), (0, 20_000_000), (AHEAD_NS, 0)] {
            check(rate, sizes, ppm, ahead, delay);
        }
    }
}

#[test]
fn short_packets_tolerate_clock_drift_without_following_callback_jitter() {
    for rate in [48_000, 96_000] {
        matrix(rate, &[128]);
    }
}

#[test]
fn packet_size_changes_tolerate_clock_drift_without_following_callback_jitter() {
    for rate in [44_100, 48_000] {
        matrix(rate, &[127, 113, 480, 511, 240, 441, 160, 1024]);
    }
}
