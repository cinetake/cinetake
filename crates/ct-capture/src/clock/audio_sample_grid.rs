//! Quantized device clocks must not cut samples or insert artificial silence.

use super::{RecordingClock, State};
use crate::{audio::AudioBlock, session::SessionMux};
use ct_media::{AudioDecoder, AudioSettings, AudioStream, MediaWriter};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

struct Fixture(PathBuf);
static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

impl Fixture {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        // A wall-clock timestamp alone need not distinguish parallel tests.
        // Keep exclusive creation and leave every pre-existing path untouched.
        for _ in 0..128 {
            let sequence = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "ct-sample-grid-{}-{nonce}-{sequence}",
                std::process::id()
            ));
            match std::fs::create_dir(&root) {
                Ok(()) => return Self(root.join("generated.mka")),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("could not create exclusive sample-grid fixture: {error}"),
            }
        }
        panic!("could not allocate an unused sample-grid fixture directory");
    }

    fn remove(&self) {
        std::fs::remove_file(&self.0).unwrap();
        std::fs::remove_dir(self.0.parent().unwrap()).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // Panic cleanup is restricted to this exclusively created fixture.
        let _ = std::fs::remove_file(&self.0);
        let _ = std::fs::remove_dir(self.0.parent().unwrap());
    }
}

fn pair(index: usize) -> [f32; 2] {
    let value = (index + 1) as f32 / 8192.0;
    [value, -value]
}

fn check(rate: u32, phase_ns: u64, blocks: &[(usize, usize)]) {
    check_with_pause(rate, phase_ns, blocks, false);
}

fn check_with_pause(rate: u32, phase_ns: u64, blocks: &[(usize, usize)], paused: bool) {
    check_until(rate, phase_ns, blocks, paused, 100_000_000);
}

fn check_until(rate: u32, phase_ns: u64, blocks: &[(usize, usize)], paused: bool, stop_ns: u64) {
    check_boundaries(rate, phase_ns, blocks, paused, stop_ns, 30_000_000);
}

fn check_boundaries(
    rate: u32,
    phase_ns: u64,
    blocks: &[(usize, usize)],
    paused: bool,
    stop_ns: u64,
    pause_start_ns: u64,
) {
    check_boundaries_with_silence(rate, phase_ns, blocks, paused, stop_ns, pause_start_ns, &[]);
}

fn check_boundaries_with_silence(
    rate: u32,
    phase_ns: u64,
    blocks: &[(usize, usize)],
    paused: bool,
    stop_ns: u64,
    pause_start_ns: u64,
    silent_blocks: &[(usize, usize)],
) {
    let fixture = Fixture::new();
    let origin = Instant::now();
    let clock = RecordingClock {
        state: Arc::new(Mutex::new(State {
            start: origin,
            pauses: if paused {
                vec![
                    origin + Duration::from_nanos(pause_start_ns)
                        ..origin + Duration::from_nanos(50_013_700),
                ]
            } else {
                vec![]
            },
            paused_at: None,
            stopped_at: Some(origin + Duration::from_nanos(stop_ns)),
        })),
    };
    let stream = AudioStream {
        settings: AudioSettings {
            encoder: "pcm_f32le".into(),
            sample_rate: rate,
            channels: 2,
            bitrate: None,
        },
        title: None,
    };
    let writer = MediaWriter::create_recording(&fixture.0, &[], &[stream]).unwrap();
    let mut mux = SessionMux::new(writer, vec![], vec![rate]);
    let mut expected = vec![0.0; (rate / 10) as usize * 2];
    let epochs = if paused {
        vec![
            (0, phase_ns, 0),
            (
                50_013_700,
                0,
                (pause_start_ns * u64::from(rate) / 1_000_000_000) as usize,
            ),
        ]
    } else {
        vec![(0, phase_ns, 0)]
    };
    for (wall_ns, phase_ns, timeline_start) in epochs {
        let leading = timeline_start + (phase_ns * u64::from(rate) / 1_000_000_000) as usize;
        let limit = if paused && wall_ns == 0 {
            (pause_start_ns * u64::from(rate) / 1_000_000_000) as usize * 2
        } else {
            expected.len()
        };
        for &(start, count) in blocks {
            // These are callback payloads after native packet preparation. Silent
            // blocks still have their full frame count and capture timestamps.
            let samples: Vec<_> = if silent_blocks.contains(&(start, count)) {
                vec![0.0; count * 2]
            } else {
                (start..start + count).flat_map(pair).collect()
            };
            // Build the expected timeline from source indices, not packet contents.
            for index in 0..count {
                let source = start + index;
                let values = if silent_blocks
                    .iter()
                    .any(|&(at, len)| (at..at + len).contains(&source))
                {
                    [0.0; 2]
                } else {
                    pair(source)
                };
                let position = (leading + start + index) * 2;
                if position + 2 <= limit {
                    expected[position..position + 2].copy_from_slice(&values);
                }
            }
            // WASAPI capture timestamps have 100 ns resolution. The block duration
            // still comes from its integer frame count, as in AudioTimestamps::end.
            let nanos =
                (wall_ns + phase_ns) as f64 + start as f64 * 1_000_000_000.0 / f64::from(rate);
            let quantized = Duration::from_nanos((nanos / 100.0).round() as u64 * 100);
            let span = Duration::from_secs_f64(count as f64 / f64::from(rate));
            mux.captured_audio(
                0,
                &clock,
                &AudioBlock {
                    samples,
                    received: origin + quantized + span,
                },
            )
            .unwrap();
        }
    }
    expected.truncate(clock.now().to_samples(rate) as usize * 2);
    mux.finish(clock.now()).unwrap();
    let mut decoder = AudioDecoder::open(&fixture.0, None, rate, 2).unwrap();
    let mut actual = Vec::new();
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        actual.extend(chunk.samples);
    }
    drop(decoder);
    fixture.remove();
    assert_eq!(
        actual.len(),
        expected.len(),
        "rate={rate}, phase={phase_ns}"
    );
    let mismatch = actual.iter().zip(&expected).position(|(a, e)| a != e);
    assert!(
        mismatch.is_none(),
        "rate={rate}, phase={phase_ns}, first wrong scalar sample={mismatch:?}"
    );
}

const BLOCKS: &[(usize, usize)] = &[(0, 127), (127, 113), (240, 480), (720, 17), (737, 303)];

#[test]
fn quantized_48khz_capture_preserves_every_sample() {
    check(48_000, 0, BLOCKS);
}

#[test]
fn quantized_44100hz_capture_preserves_every_sample() {
    check(44_100, 0, BLOCKS);
}

#[test]
fn explicit_zero_packets_preserve_duration_and_following_sample_positions() {
    // A post-CPAL transport control: this does not exercise WASAPI flags. Native
    // packet preparation must establish the zero payload independently.
    for rate in [44_100, 48_000, 96_000] {
        for phase in [0, 8_000] {
            check_boundaries_with_silence(
                rate,
                phase,
                BLOCKS,
                false,
                100_000_000,
                30_000_000,
                &[(127, 113), (720, 17)],
            );
        }
    }
}

#[test]
fn a_fractional_first_sample_does_not_make_later_blocks_change_grid() {
    for rate in [44_100, 48_000, 96_000] {
        for phase in [
            7_700, 8_000, 10_400, 11_100, 20_000, 43_700, 1_003_900, 1_020_000,
        ] {
            check(rate, phase, BLOCKS);
        }
    }
}

#[test]
fn genuine_single_sample_gaps_and_overlaps_are_retained() {
    check(48_000, 8_000, &[(0, 127), (128, 113), (240, 480)]);
}

#[test]
fn resumed_capture_reanchors_its_sample_grid_after_a_fractional_pause() {
    check_with_pause(48_000, 20_000, BLOCKS, true);
}

#[test]
fn sample_alignment_cannot_extend_a_block_beyond_the_frozen_stop() {
    check(48_000, 10_400, &[(0, 127), (4770, 100)]);
}

#[test]
fn fractional_stop_stays_exclusive_after_sample_grid_alignment() {
    check_until(48_000, 0, &[(0, 127), (127, 113)], false, 4_182_292);
}

#[test]
fn a_single_block_cannot_round_the_frozen_stop_up_to_an_extra_sample() {
    check_until(48_000, 0, &[(0, 20)], false, 223_958);
}

#[test]
fn a_block_just_before_stop_cannot_align_beyond_its_known_sample_bound() {
    check_until(48_000, 0, &[(0, 127), (127, 100)], false, 4_729_150);
}

#[test]
fn a_fractional_pause_cannot_consume_the_first_resumed_sample() {
    check_boundaries(
        48_000,
        0,
        &[(0, 127), (1407, 100)],
        true,
        100_000_000,
        30_015_625,
    );
}
