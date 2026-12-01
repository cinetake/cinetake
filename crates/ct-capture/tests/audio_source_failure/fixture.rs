use std::path::Path;
use std::time::{Duration, Instant};

use crossbeam_channel::{Sender, bounded};
use ct_capture::audio::{AudioBlock, AudioHealth};
use ct_capture::{RecordingClock, VoiceRecorder};

use crate::owned_recording::OwnedRecording;

pub const ERROR: &str = "injected microphone stream failure";
const RATE: u32 = 48_000;
const FRAMES: usize = 480;

pub fn source(
    with_audio: bool,
) -> (
    OwnedRecording,
    VoiceRecorder,
    Sender<AudioBlock>,
    AudioHealth,
    Vec<f32>,
) {
    let owned = OwnedRecording::new();
    let (sender, receiver) = bounded(2);
    let health = AudioHealth::default();
    let clock = RecordingClock::start();
    clock.pause();
    let recorder = VoiceRecorder::from_blocks_with_health(
        receiver,
        RATE,
        clock.clone(),
        owned.path().with_extension("mka"),
        health.clone(),
    )
    .unwrap();
    recorder.begin();
    let mut expected = Vec::new();
    if with_audio {
        // Like the existing synthetic voice tests, inject a complete 10-ms device
        // block without wall-clock sleeping. TrackWriter accounts for the small
        // resume-to-injection offset; compute that prefix from the public clock.
        let received = Instant::now() + Duration::from_millis(10);
        let prefix = (clock.at(received).unwrap().to_samples(RATE) - FRAMES as i64).max(0);
        expected.resize(prefix as usize * 2, 0.0);
        let samples: Vec<_> = (0..FRAMES)
            .flat_map(|index| {
                if index < FRAMES / 2 {
                    [0.25, -0.125]
                } else {
                    [-0.25, 0.125]
                }
            })
            .collect();
        expected.extend_from_slice(&samples);
        sender.send(AudioBlock { samples, received }).unwrap();
    }
    (owned, recorder, sender, health, expected)
}

pub fn wait_until(mut predicate: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + Duration::from_secs(2);
    while Instant::now() < until {
        if predicate() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    false
}

pub fn assert_pcm(path: &Path, expected: &[f32]) {
    let info = ct_media::probe(path).unwrap();
    assert!(info.video.is_empty());
    assert_eq!(info.audio.len(), 1);
    assert_eq!(info.audio[0].codec, "flac");
    let mut decoder = ct_media::AudioDecoder::open(path, None, RATE, 2).unwrap();
    let mut actual = Vec::new();
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        actual.extend(chunk.samples);
        assert!(
            actual.len() <= expected.len(),
            "unexpected extra partial-take samples"
        );
    }
    assert_eq!(
        actual, expected,
        "all accepted PCM survives source-failure finalization"
    );
}
