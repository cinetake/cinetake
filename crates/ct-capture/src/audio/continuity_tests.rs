//! Generated PCM only: contiguous device packets stay contiguous when callback
//! arrival, rather than the device, bounds their time. No device is opened.

use super::*;
use crate::session::SessionMux;
use ct_media::{AudioDecoder, AudioSettings, AudioStream, MediaWriter};
use std::time::{SystemTime, UNIX_EPOCH};

// Independent expected bound; the regression also compiles against the old clock.
const DEVICE_TOLERANCE: Duration = Duration::from_millis(5);
const RATE: u32 = 48_000;
/// One 10-ms shared-mode packet at 48 kHz.
const FRAMES: usize = 480;
const PACKET_US: u64 = 10_000;
/// Callback delivery latency after each packet's last sample, first packet first.
const LATENCY_US: [u64; 12] = [
    3_000, 1_000, 2_500, 700, 2_900, 1_600, 3_100, 900, 2_200, 1_300, 2_800, 600,
];
/// Device time far ahead of the callback clock, as in the reported 86-hour take.
const AHEAD_US: u64 = 311_800_000_000;
/// Callback clock (StreamInstant) at the first receipt.
const CALLBACK_US: u64 = 1_000_000;

/// How the device stamps the first sample of packet `index` (in callback-clock µs).
type DeviceTime = fn(usize, u64) -> u64;

fn pair(frame: usize) -> [f32; 2] {
    let value = (frame + 1) as f32 / 65_536.0;
    [value, -value]
}

/// Sends generated packets through the real callback clock, mux, encoder and
/// decoder. `lost` packets are never delivered; device time still advances.
/// Returns the decoded PCM and the expected PCM for a contiguous recording whose
/// first delivered packet ends `first_end_before_receipt_us` before its receipt.
fn record(
    device: DeviceTime,
    lost: &[usize],
    first_end_before_receipt_us: u64,
) -> (Vec<f32>, Vec<f32>) {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "ct-audio-continuity-{}-{nonce}",
        std::process::id()
    ));
    std::fs::create_dir(&directory).unwrap();
    let path = directory.join("generated.mka");
    let stream = AudioStream {
        settings: AudioSettings {
            encoder: "pcm_f32le".into(),
            sample_rate: RATE,
            channels: 2,
            bitrate: None,
        },
        title: Some("generated microphone".into()),
    };
    let writer = MediaWriter::create_recording(&path, &[], &[stream]).unwrap();
    let mut mux = SessionMux::new(writer, vec![], vec![RATE]);
    let clock = RecordingClock::start();
    // Virtual receipts avoid depending on scheduler timing.
    let receipt = Instant::now() + Duration::from_millis(40);
    let first_end = receipt - Duration::from_micros(first_end_before_receipt_us);
    let packets = LATENCY_US.len() + lost.len();
    let end = clock
        .at(receipt + Duration::from_micros(PACKET_US * packets as u64 + 20_000))
        .unwrap();
    let prefix = clock
        .at(first_end - Duration::from_micros(PACKET_US))
        .unwrap()
        .to_samples(RATE) as usize;
    let mut expected = vec![0.0; end.to_samples(RATE) as usize * 2];
    let mut timestamps = AudioTimestamps::default();
    let mut latencies = LATENCY_US.iter();
    for index in (0..packets).filter(|index| !lost.contains(index)) {
        // Receipt of packet `index` relative to the first receipt: its true end
        // lies `latency` before it.
        let arrival = PACKET_US * index as u64 + *latencies.next().unwrap() - LATENCY_US[0];
        let mut samples = Vec::with_capacity(FRAMES * 2);
        for frame in index * FRAMES..(index + 1) * FRAMES {
            samples.extend(pair(frame));
            let at = (prefix + frame) * 2;
            expected[at..at + 2].copy_from_slice(&pair(frame));
        }
        let received = timestamps.end(
            receipt + Duration::from_micros(arrival),
            cpal::InputStreamTimestamp {
                callback: cpal::StreamInstant::from_micros(CALLBACK_US + arrival),
                capture: cpal::StreamInstant::from_micros(device(
                    index,
                    CALLBACK_US + PACKET_US * index as u64 - LATENCY_US[0] - PACKET_US,
                )),
            },
            FRAMES,
            RATE,
        );
        mux.captured_audio(0, &clock, &AudioBlock { samples, received })
            .unwrap();
    }
    mux.finish(end).unwrap();
    let mut decoder = AudioDecoder::open(&path, None, RATE, 2).unwrap();
    let mut decoded = Vec::new();
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        decoded.extend(chunk.samples);
    }
    drop(decoder);
    // Remove the exclusively created fixture before any assertion.
    std::fs::remove_file(&path).unwrap();
    std::fs::remove_dir(&directory).unwrap();
    (decoded, expected)
}

/// Fails unless the decoded take equals `expected`, except that up to
/// `max_dropped` generated frames may be skipped where arrival proved the origin
/// too late. Silence is never inserted inside such a take.
fn assert_contiguous(decoded: &[f32], expected: &[f32], max_dropped: usize) {
    use std::collections::{HashMap, HashSet};
    // (generated frame identity, decoded frame position)
    let generated = |pcm: &[f32]| {
        pcm.as_chunks::<2>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, frame)| frame[0] > 0.0)
            .map(|(at, frame)| ((frame[0] * 65_536.0) as usize, at))
            .collect::<Vec<_>>()
    };
    let wanted = generated(expected);
    let found = generated(decoded);
    let found_frames: HashSet<_> = found.iter().map(|&(frame, _)| frame).collect();
    let missing = wanted
        .iter()
        .filter(|(frame, _)| !found_frames.contains(frame))
        .count();
    let silent = match (found.first(), found.last()) {
        (Some(&(_, first)), Some(&(_, last))) => decoded[first * 2..(last + 1) * 2]
            .as_chunks::<2>()
            .0
            .iter()
            .filter(|frame| frame[0] == 0.0)
            .count(),
        _ => 0,
    };
    // A skipped-frame allowance permits only omissions, never changed channel
    // data or invented identities that happen to preserve increasing left IDs.
    let wanted_payload: HashMap<_, _> = wanted
        .iter()
        .map(|&(identity, at)| (identity, [expected[at * 2], expected[at * 2 + 1]]))
        .collect();
    let (decoded_frames, remainder) = decoded.as_chunks::<2>();
    let valid_payload = remainder.is_empty()
        && decoded_frames.iter().all(|frame| {
            *frame == [0.0, 0.0]
                || wanted_payload.get(&((frame[0] * 65_536.0) as usize)) == Some(frame)
        });
    // Skipped frames only move later frames earlier: positions stay consecutive.
    let skipped_only = max_dropped > 0
        && valid_payload
        && decoded.len() == expected.len()
        && found.first() == wanted.first()
        && silent == 0
        && missing <= max_dropped
        && found
            .windows(2)
            .all(|pair| pair[0].0 < pair[1].0 && pair[0].1 + 1 == pair[1].1);
    let wanted: HashSet<_> = wanted.into_iter().collect();
    let moved = found.iter().filter(|found| !wanted.contains(found)).count();
    assert!(
        decoded == expected || skipped_only,
        "contiguous device PCM: {missing} generated frames dropped (allowed {max_dropped}), \
         {silent} silent frames inserted inside the take, {moved} frames misplaced \
         (decoded {} / expected {} scalars)",
        decoded.len(),
        expected.len(),
    );
}

#[test]
fn device_time_ahead_of_receipt_keeps_pcm_contiguous_when_later_callbacks_arrive_sooner() {
    // As in the reported take: every device timestamp is far ahead of the callback
    // clock with exact packet spacing. The first callback arrived later after its
    // packet than most following ones; its receipt is the provisional origin.
    let (decoded, expected) = record(|_, capture| capture + AHEAD_US, &[], 0);
    // Packets never end after their arrival, so each sooner arrival proves the
    // origin late by at most the first latency minus the smallest one.
    let proven_late = LATENCY_US[0] - LATENCY_US.iter().min().unwrap();
    let max_dropped = (proven_late * u64::from(RATE)).div_ceil(1_000_000) as usize
        // One rounding frame per possible correction.
        + LATENCY_US.len();
    assert_contiguous(&decoded, &expected, max_dropped);
}

#[test]
fn device_time_jumping_ahead_keeps_pcm_contiguous_despite_callback_jitter() {
    // Credible device time first, then a lasting forward jump: from there on only
    // the callback arrival bounds each packet.
    let (decoded, expected) = record(
        |index, capture| {
            if index < 4 {
                capture
            } else {
                capture + 3_600_000_000
            }
        },
        &[],
        LATENCY_US[0],
    );
    assert_contiguous(&decoded, &expected, 0);
}

#[test]
fn credible_device_time_keeps_pcm_contiguous_despite_callback_jitter() {
    let (decoded, expected) = record(|_, capture| capture, &[], LATENCY_US[0]);
    assert_contiguous(&decoded, &expected, 0);
}

#[test]
fn a_backlog_resynchronization_sizes_a_later_gap_by_the_lost_packet_only() {
    // Device time far ahead; six packets arrive as one backlog burst, each proving
    // the provisional origin late and re-synchronizing to its receipt. After a
    // stall that loses packet 6, the gap between the ends of packets 5 and 7 must
    // be exactly that packet's 10 ms plus packet 7's own span.
    let receipt = Instant::now();
    let mut timestamps = AudioTimestamps::default();
    let mut ends = Vec::new();
    for (index, arrival_us) in [
        (0, 0),
        (1, 10),
        (2, 20),
        (3, 30),
        (4, 40),
        (5, 50),
        (7, 70_000),
        (8, 71_000),
    ] {
        let end = timestamps.end(
            receipt + Duration::from_micros(arrival_us),
            cpal::InputStreamTimestamp {
                callback: cpal::StreamInstant::from_micros(CALLBACK_US + arrival_us),
                capture: cpal::StreamInstant::from_micros(AHEAD_US + PACKET_US * index),
            },
            FRAMES,
            RATE,
        );
        ends.push(end.duration_since(receipt).as_micros());
    }
    assert_eq!(
        ends,
        [0, 10, 20, 30, 40, 50, 20_050, 30_050],
        "the backlog's first provisional origin must not size the later gap"
    );
}

#[test]
fn credible_device_time_still_reports_a_lost_packet_as_silence() {
    // The lost packet's 480 frames stay silent at their device-time position.
    let (decoded, expected) = record(|_, capture| capture, &[6], LATENCY_US[0]);
    assert_contiguous(&decoded, &expected, 0);
}

/// Feeds ten minutes of packets from a device clock taking `period_ns` per
/// 480-frame packet (10 ms nominal), optionally stamped `ahead_ns` into the
/// future and delivered `delay_ns` later than usual. Asserts that no packet ends
/// after its arrival.
fn drift(period_ns: u64, ahead_ns: u64, delay_ns: u64) -> Drift {
    let base = Instant::now();
    let mut timestamps = AudioTimestamps::default();
    let mut drift = Drift::default();
    let mut previous: Option<Instant> = None;
    for index in 0..60_000u64 {
        let true_end = 20_000_000 + index * period_ns;
        let arrival = true_end + delay_ns + LATENCY_US[index as usize % LATENCY_US.len()] * 1_000;
        let end = timestamps.end(
            base + Duration::from_nanos(arrival),
            cpal::InputStreamTimestamp {
                callback: cpal::StreamInstant::from_nanos(CALLBACK_US * 1_000 + arrival),
                capture: cpal::StreamInstant::from_nanos(
                    CALLBACK_US * 1_000 + true_end - period_ns + ahead_ns,
                ),
            },
            FRAMES,
            RATE,
        );
        assert!(
            end <= base + Duration::from_nanos(arrival),
            "packet {index} ends after its callback arrival"
        );
        let truth = base + Duration::from_nanos(true_end);
        drift.offset = drift.offset.max(distance(end, truth));
        if let Some(previous) = previous {
            let step = distance(end, previous + Duration::from_millis(10));
            if !step.is_zero() {
                drift.corrections += 1;
                drift.step = drift.step.max(step);
                drift.total += step;
            }
        }
        previous = Some(end);
    }
    drift
}

/// Largest distance from the true packet ends, and the re-synchronizations:
/// their count, largest and summed skip or silence.
#[derive(Debug, Default)]
struct Drift {
    offset: Duration,
    corrections: usize,
    step: Duration,
    total: Duration,
}

fn distance(a: Instant, b: Instant) -> Duration {
    a.saturating_duration_since(b)
        .max(b.saturating_duration_since(a))
}

#[test]
fn device_clock_drift_stays_bounded_without_scheduling_past_arrival() {
    let latest = Duration::from_micros(*LATENCY_US.iter().max().unwrap());
    // A sooner arrival may prove the receipt origin late by this much once.
    let proven_late = Duration::from_micros(LATENCY_US[0] - LATENCY_US.iter().min().unwrap());
    for period_ns in [9_999_000u64, 10_001_000] {
        // ±100 ppm against the callback clock: 60 ms over ten minutes. Credible
        // device time, also when deliveries lag by more than the device tolerance,
        // and device time far ahead (the receipt origin may lag by a latency).
        // All corrections together may only remove the drift and the proven
        // origin error; following delivery jitter would add up to seconds.
        let clock_drift = Duration::from_nanos(60_000 * period_ns.abs_diff(10_000_000));
        for (ahead_ns, delay_ns) in [(0, 0), (0, 20_000_000), (AHEAD_US * 1_000, 0)] {
            let drift = drift(period_ns, ahead_ns, delay_ns);
            assert!(
                drift.offset <= DEVICE_TOLERANCE + latest
                    && drift.step <= DEVICE_TOLERANCE + Duration::from_micros(2)
                    && drift.total <= clock_drift + proven_late + Duration::from_millis(1),
                "{period_ns} ns packets, {ahead_ns} ns ahead, delayed {delay_ns} ns: {drift:?}"
            );
        }
    }
}

#[test]
fn skipped_frame_oracle_accepts_only_exact_stereo_source_frames() {
    let expected = [[0.0, 0.0], pair(0), pair(1), pair(2), pair(3), [0.0, 0.0]].concat();
    let skipped = [
        [0.0, 0.0],
        pair(0),
        pair(2),
        pair(3),
        [0.0, 0.0],
        [0.0, 0.0],
    ]
    .concat();
    assert_contiguous(&expected, &expected, 0);
    assert_contiguous(&skipped, &expected, 2);

    let mut wrong_right = skipped.clone();
    wrong_right[5] = 0.0;
    let mut invented_identity = skipped.clone();
    invented_identity[6..8].copy_from_slice(&pair(4));
    let mut fractional_identity = skipped.clone();
    fractional_identity[4] += 0.25 / 65_536.0;
    let mut mismatched_silence = skipped;
    mismatched_silence[1] = 0.125;
    for (label, corrupted) in [
        ("right-channel change", wrong_right),
        ("unknown frame identity", invented_identity),
        ("fractional frame identity", fractional_identity),
        (
            "non-silent right channel beside zero left",
            mismatched_silence,
        ),
    ] {
        assert!(
            std::panic::catch_unwind(|| assert_contiguous(&corrupted, &expected, 2)).is_err(),
            "the permitted-skip oracle accepted {label}",
        );
    }
}
