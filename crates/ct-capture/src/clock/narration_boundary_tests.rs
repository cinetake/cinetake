//! Generated narration packets must honor known recording begin/pause boundaries.

use super::{RecordingClock, State};
use crate::{VoiceRecorder, audio::AudioBlock};
use crossbeam_channel::bounded;
use ct_media::AudioDecoder;
use ct_model::Time;
use std::{
    ops::Range,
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
        let directory = std::env::temp_dir().join(format!(
            "ct-narration-boundary-{}-{stamp}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).unwrap();
        Self(directory)
    }

    fn clean(self) {
        std::fs::remove_dir_all(&self.0).expect("remove the exclusively created narration fixture");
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

fn pair(source_frame: usize) -> [f32; 2] {
    let value = (source_frame + 1) as f32 / 8_192.0;
    [value, -value * 0.5]
}

fn check(
    rate: u32,
    packet_ms: u64,
    pauses: &[Range<u64>],
    paused_at_ms: Option<u64>,
    retained_source_ms: &[Range<usize>],
) {
    let fixture = Fixture::new();
    let path = fixture.0.join("generated.mka");
    let origin = Instant::now();
    // Construct exact history rather than racing a wall-clock pause/resume. This
    // is the same clock state exposed to the real callback/encoder after begin.
    let clock = RecordingClock {
        state: Arc::new(Mutex::new(State {
            start: origin,
            pauses: pauses
                .iter()
                .map(|range| {
                    origin + Duration::from_millis(range.start)
                        ..origin + Duration::from_millis(range.end)
                })
                .collect(),
            paused_at: paused_at_ms.map(|at| origin + Duration::from_millis(at)),
            stopped_at: None,
        })),
    };
    let (sender, receiver) = bounded(1);
    let recorder = VoiceRecorder::from_blocks(receiver, rate, clock, path.clone()).unwrap();
    let frames = (packet_ms * u64::from(rate) / 1_000) as usize;
    sender
        .send(AudioBlock {
            samples: (0..frames).flat_map(pair).collect(),
            received: origin + Duration::from_millis(packet_ms),
        })
        .unwrap();
    drop(sender);
    let recording = recorder.stop().unwrap();

    // Explicit source ranges are independent of the production clock mapper.
    // Every tested boundary is an exact sample at both 44.1 and 48 kHz.
    let expected: Vec<_> = retained_source_ms
        .iter()
        .flat_map(|range| {
            let first = range.start * rate as usize / 1_000;
            let end = range.end * rate as usize / 1_000;
            (first..end).flat_map(pair)
        })
        .collect();
    let mut decoder = AudioDecoder::open(&path, None, rate, 2).unwrap();
    let mut actual = Vec::new();
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        actual.extend(chunk.samples);
    }
    drop(decoder);
    fixture.clean();
    assert_eq!(
        actual, expected,
        "rate={rate}, pauses={pauses:?}, paused_at={paused_at_ms:?}"
    );
    assert_eq!(
        recording.duration,
        Time::from_samples((expected.len() / 2) as i64, rate)
    );
}

#[test]
fn narration_begin_inside_a_callback_excludes_the_pre_begin_prefix() {
    for rate in [44_100, 48_000] {
        check(
            rate,
            20,
            std::slice::from_ref(&(0..10)),
            None,
            std::slice::from_ref(&(10..20)),
        );
    }
}

#[test]
fn narration_packet_crossing_a_completed_pause_keeps_both_active_parts() {
    for rate in [44_100, 48_000] {
        check(
            rate,
            30,
            std::slice::from_ref(&(10..20)),
            None,
            &[0..10, 20..30],
        );
    }
}

#[test]
fn narration_packet_ending_in_a_current_pause_keeps_only_its_active_prefix() {
    for rate in [44_100, 48_000] {
        check(rate, 20, &[], Some(10), std::slice::from_ref(&(0..10)));
    }
}

#[test]
fn narration_unpaused_packet_keeps_every_original_sample() {
    for rate in [44_100, 48_000] {
        check(rate, 20, &[], None, std::slice::from_ref(&(0..20)));
    }
}
