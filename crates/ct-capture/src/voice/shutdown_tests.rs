//! Exercise the real encoder across an explicit producer-quiescence handshake.

use super::*;
use crossbeam_channel::bounded;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

struct Output(PathBuf);

impl Output {
    fn new() -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("ct-voice-tail-{}-{stamp}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("remove the exclusively created sound fixture");
    }
}

#[test]
fn close_quiesces_the_producer_before_stop_and_preserves_its_distinct_tail() {
    for failed_before_close in [false, true] {
        let output = Output::new();
        let path = output.0.join("tail.mka");
        let (sender, receiver) = bounded(2);
        let clock = RecordingClock::start();
        clock.pause();
        let health = AudioHealth::default();
        let mut recorder = VoiceRecorder::from_blocks_with_health(
            receiver,
            48_000,
            clock.clone(),
            path.clone(),
            health.clone(),
        )
        .unwrap();
        recorder.begin();
        let received = Instant::now() + Duration::from_millis(10);
        let prefix = (clock.at(received).unwrap().to_samples(48_000) - 480).max(0);
        let first = vec![0.25; 960];
        let tail: Vec<_> = (0..480).flat_map(|_| [-0.5, 0.125]).collect();
        sender
            .send(AudioBlock {
                samples: first.clone(),
                received,
            })
            .unwrap();
        let (close_tx, close_rx) = bounded(1);
        let (done_tx, done_rx) = bounded(1);
        let stop = recorder.stop.clone();
        let callback_health = health.clone();
        let tail_copy = tail.clone();
        let producer = std::thread::spawn(move || {
            close_rx.recv_timeout(Duration::from_secs(2)).unwrap();
            let stopped_too_early = stop.load(Ordering::Relaxed);
            callback_health.report(AudioCaptureError::Device("teardown-only callback".into()));
            sender
                .send(AudioBlock {
                    samples: tail_copy,
                    received: received + Duration::from_millis(10),
                })
                .unwrap();
            drop(sender);
            done_tx.send(stopped_too_early).unwrap();
        });
        if failed_before_close {
            health.report(AudioCaptureError::Device("first source fault".into()));
        }
        let frames = recorder
            .shutdown_with(|capture| {
                assert!(capture.is_none());
                close_tx.send(()).unwrap();
                let stopped_too_early = done_rx.recv_timeout(Duration::from_secs(2)).unwrap();
                producer.join().unwrap();
                assert!(
                    !stopped_too_early,
                    "encoder Stop preceded the final accepted callback"
                );
            })
            .unwrap();
        assert!(recorder.stop.load(Ordering::Relaxed));
        assert_eq!(frames, prefix + 960);
        if failed_before_close {
            assert_eq!(
                health.failure().unwrap().to_string(),
                "audio device error: first source fault"
            );
        } else {
            assert!(
                health.failure().is_none(),
                "intentional close manufactured a failure"
            );
        }
        let mut decoder = ct_media::AudioDecoder::open(&path, None, 48_000, 2).unwrap();
        let mut actual = Vec::new();
        while let Some(chunk) = decoder.next_chunk().unwrap() {
            actual.extend(chunk.samples);
        }
        let mut expected = vec![0.0; prefix as usize * 2];
        expected.extend(first);
        expected.extend(tail);
        assert_eq!(actual, expected);
        drop(decoder);
        drop(recorder);
    }
}

#[test]
fn an_encoder_open_error_cannot_become_a_playable_source_partial() {
    let output = Output::new();
    let path = output.0.join("blocked.mka");
    std::fs::create_dir(&path).unwrap();
    let worker_path = path.clone();
    // A real writer failure, with a simultaneously failed source. No device or
    // storage-exhaustion simulation is needed to test result precedence.
    let encoder = std::thread::spawn(move || {
        let stream = AudioStream {
            settings: AudioSettings {
                encoder: "flac".into(),
                sample_rate: 48_000,
                channels: 2,
                bitrate: None,
            },
            title: None,
        };
        match MediaWriter::create_multi(&worker_path, &[], &[stream], &[]) {
            Err(error) => Err(VoiceError::Media(error)),
            Ok(_) => panic!("an output directory unexpectedly opened as a file"),
        }
    });
    let health = AudioHealth::default();
    health.report(AudioCaptureError::Device("secondary source failure".into()));
    let recorder = VoiceRecorder {
        capture: None,
        clock: RecordingClock::start(),
        stop: Arc::new(AtomicBool::new(false)),
        encoder: Some(encoder),
        output: path.clone(),
        sample_rate: 48_000,
        health,
    };
    assert!(matches!(recorder.stop(), Err(VoiceError::Media(_))));
    assert!(
        path.is_dir(),
        "failed source cleanup must not remove an unrelated directory"
    );
}
