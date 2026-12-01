//! Malformed synthetic capture blocks fail before touching the shared audio track.

use super::{RecordingClock, State};
use crate::{audio::AudioBlock, session::AudioTrack};
use ct_media::{AudioDecoder, AudioSettings, AudioStream, MediaWriter};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const RATE: u32 = 48_000;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let target = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
        std::fs::create_dir_all(&target).unwrap();
        let root = target.join(format!(
            "narration-guard-{}-{nonce}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&root).unwrap();
        Self(root)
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
enum Mode {
    Active,
    Paused,
    CrossingBegin,
}

fn check(mode: Mode, scalar_count: usize) {
    let fixture = Fixture::new();
    let path = fixture.0.join("generated.mka");
    let stream = AudioStream {
        settings: AudioSettings {
            encoder: "pcm_f32le".into(),
            sample_rate: RATE,
            channels: 2,
            bitrate: None,
        },
        title: None,
    };
    let mut writer = MediaWriter::create_recording(&path, &[], &[stream]).unwrap();
    let origin = Instant::now();
    let mut pauses = Vec::new();
    if matches!(mode, Mode::CrossingBegin) {
        pauses.push(origin..origin + Duration::from_millis(10));
    }
    let clock = RecordingClock {
        state: Arc::new(Mutex::new(State {
            start: origin,
            pauses,
            paused_at: matches!(mode, Mode::Paused).then_some(origin + Duration::from_millis(10)),
            stopped_at: None,
        })),
    };
    let mut track = AudioTrack::new(RATE);
    let before = format!("{track:?}");
    let received = if scalar_count == 0 {
        origin + Duration::from_secs(3_600)
    } else if matches!(mode, Mode::CrossingBegin) {
        // A purported one-frame packet straddles the exact begin boundary.
        origin + Duration::from_millis(10) + Duration::from_nanos(10_417)
    } else {
        origin + Duration::from_millis(20)
    };
    let result = track.write_captured(
        &mut writer,
        0,
        &clock,
        &AudioBlock {
            samples: vec![0.25; scalar_count],
            received,
        },
    );
    if scalar_count == 0 {
        assert!(result.is_ok(), "empty block is a valid no-op: {mode:?}");
    } else {
        assert!(
            result.is_err(),
            "odd scalar count {scalar_count} was accepted in {mode:?}"
        );
    }
    assert_eq!(track.frames(), 0);
    assert_eq!(
        format!("{track:?}"),
        before,
        "packet changed the sample anchor"
    );

    // Resume the exact fixture history without a scheduling-dependent sleep.
    {
        let mut state = clock.lock();
        if let Some(paused_at) = state.paused_at.take() {
            state
                .pauses
                .push(paused_at..origin + Duration::from_millis(30));
        }
    }
    let payload: Vec<_> = (0..480)
        .flat_map(|frame| {
            let sample = (frame + 1) as f32 / 4_096.0;
            [sample, -sample * 0.5]
        })
        .collect();
    track
        .write_captured(
            &mut writer,
            0,
            &clock,
            &AudioBlock {
                samples: payload.clone(),
                received: origin + Duration::from_millis(40),
            },
        )
        .unwrap();
    let leading = match mode {
        Mode::Active => 1_440,
        Mode::Paused => 480,
        Mode::CrossingBegin => 960,
    };
    let mut expected = vec![0.0; leading * 2];
    expected.extend(payload);
    assert_eq!(track.frames(), leading as i64 + 480);
    writer.finish().unwrap();
    let mut decoder = AudioDecoder::open(&path, None, RATE, 2).unwrap();
    let mut actual = Vec::new();
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        actual.extend(chunk.samples);
    }
    drop(decoder);
    fixture.clean();
    assert_eq!(
        actual, expected,
        "valid payload changed after {mode:?}, scalar_count={scalar_count}"
    );
}

#[test]
fn malformed_narration_capture_blocks_cannot_change_samples_or_anchor() {
    for mode in [Mode::Active, Mode::Paused, Mode::CrossingBegin] {
        for scalar_count in [1, 3] {
            check(mode, scalar_count);
        }
    }
}

#[test]
fn empty_narration_capture_blocks_are_no_ops_without_future_padding() {
    for mode in [Mode::Active, Mode::Paused, Mode::CrossingBegin] {
        check(mode, 0);
    }
}
