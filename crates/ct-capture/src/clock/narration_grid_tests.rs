//! Narration retains integer sample spacing across quantized callback timestamps.

use super::{RecordingClock, State};
use crate::{VoiceRecorder, audio::AudioBlock};
use crossbeam_channel::bounded;
use ct_media::AudioDecoder;
use ct_model::Time;
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let target = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
        std::fs::create_dir_all(&target).unwrap();
        let directory = target.join(format!(
            "narration-grid-{}-{stamp}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).unwrap();
        Self(directory)
    }

    fn path(&self) -> PathBuf {
        self.0.join("generated.mka")
    }

    fn clean(self) {
        std::fs::remove_dir_all(&self.0).unwrap();
        assert!(!self.0.exists());
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if self.0.exists() {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Boundary {
    Contiguous,
    MissingSample,
    RepeatedSample,
}

fn payload(block: usize, frames: usize) -> Vec<f32> {
    (0..frames)
        .flat_map(|frame| {
            // Both channels remain exact even through 16-bit FLAC conversion.
            let sample = (block * 1_024 + frame + 1) as f32 / 16_384.0;
            [sample, -sample * 0.5]
        })
        .collect()
}

fn check(rate: u32, phase_ns: u64, boundary: Boundary) {
    let fixture = Fixture::new();
    let origin = Instant::now();
    let clock = RecordingClock {
        state: Arc::new(Mutex::new(State {
            start: origin,
            pauses: Vec::new(),
            paused_at: None,
            stopped_at: None,
        })),
    };
    let (sender, receiver) = bounded(8);
    let recorder = VoiceRecorder::from_blocks(receiver, rate, clock, fixture.path()).unwrap();

    let lengths = [rate as usize / 100, 127, 113, 480, 511];
    let mut starts = [0; 5];
    for index in 1..starts.len() {
        starts[index] = starts[index - 1] + lengths[index - 1];
        if index == 2 {
            match boundary {
                Boundary::Contiguous => {}
                Boundary::MissingSample => starts[index] += 1,
                Boundary::RepeatedSample => starts[index] -= 1,
            }
        }
    }
    // The source starts within its first sample, independently of timestamp
    // rounding; every tested phase must retain the same zero initial frame index.
    assert!(phase_ns * u64::from(rate) < 1_000_000_000);
    let total = starts[4] + lengths[4];
    let mut expected = vec![0.0; total * 2];
    let mut occupied = vec![false; total];
    for (block, (&start, &frames)) in starts.iter().zip(&lengths).enumerate() {
        let samples = payload(block, frames);
        for frame in 0..frames {
            let position = start + frame;
            if !occupied[position] {
                expected[position * 2..position * 2 + 2]
                    .copy_from_slice(&samples[frame * 2..frame * 2 + 2]);
                occupied[position] = true;
            }
        }

        // The callback's capture start is quantized, while its duration comes
        // from the actual integer frame count, matching AudioTimestamps::end.
        let source_ns = phase_ns as f64 + start as f64 * 1_000_000_000.0 / f64::from(rate);
        let capture = Duration::from_nanos((source_ns / 100.0).round() as u64 * 100);
        let span = Duration::from_secs_f64(frames as f64 / f64::from(rate));
        sender
            .send(AudioBlock {
                samples,
                received: origin + capture + span,
            })
            .unwrap();
    }
    // Synthetic packets can end after this call's wall time. This retains the
    // existing VoiceRecorder producer-quiescence contract without a new stop cut.
    let recording = recorder.stop().unwrap();
    drop(sender);
    let mut decoder = AudioDecoder::open(&recording.path, None, rate, 2).unwrap();
    let mut actual = Vec::new();
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        actual.extend(chunk.samples);
    }
    drop(decoder);
    fixture.clean();
    assert_eq!(
        actual.len(),
        expected.len(),
        "length: rate={rate}, phase={phase_ns}, boundary={boundary:?}"
    );
    assert_eq!(
        actual, expected,
        "exact PCM: rate={rate}, phase={phase_ns}, boundary={boundary:?}"
    );
    assert_eq!(recording.duration, Time::from_samples(total as i64, rate));
}

fn check_rates(boundary: Boundary) {
    for rate in [44_100, 48_000] {
        let lower_half_tick = 500_000_000_u64 / (u64::from(rate) * 100) * 100;
        for phase in [0, 13_700, lower_half_tick, lower_half_tick + 100] {
            check(rate, phase, boundary);
        }
    }
}

#[test]
fn variable_narration_callbacks_keep_every_sample_at_both_capture_rates() {
    check_rates(Boundary::Contiguous);
}

#[test]
fn a_single_missing_narration_sample_stays_silent_on_the_source_clock() {
    check_rates(Boundary::MissingSample);
}

#[test]
fn a_single_repeated_narration_sample_is_not_played_twice() {
    check_rates(Boundary::RepeatedSample);
}
