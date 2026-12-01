//! Cooperative decoder interruption preserves source samples and differs from EOF.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use ct_media::{AudioDecoder, AudioSettings, AudioStream, MediaError, MediaWriter};
use ct_model::Time;

const RATE: u32 = 48_000;
const FRAMES: usize = 48_000;

struct Fixture {
    directory: PathBuf,
    path: PathBuf,
}

fn samples(from: usize, count: usize) -> Vec<f32> {
    (from..from + count)
        .flat_map(|index| {
            let value = 0.0625 + index as f32 / 4_194_304.0;
            [value, -value * 0.5]
        })
        .collect()
}

impl Fixture {
    fn new(short_second_stream: bool) -> Self {
        Self::encoded("pcm_f32le", short_second_stream)
    }

    fn encoded(codec: &str, short_second_stream: bool) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory =
            std::env::temp_dir().join(format!("ct-audio-interrupt-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        let fixture = Self {
            path: directory.join("generated.mka"),
            directory,
        };
        let streams: Vec<_> = (0..if short_second_stream { 2 } else { 1 })
            .map(|_| AudioStream {
                settings: AudioSettings {
                    encoder: codec.into(),
                    sample_rate: RATE,
                    channels: 2,
                    bitrate: (codec == "aac").then_some(192_000),
                },
                title: None,
            })
            .collect();
        let mut writer = MediaWriter::create_recording(&fixture.path, &[], &streams).unwrap();
        for chunk in samples(0, FRAMES).chunks(2048) {
            writer.write_audio_to(0, chunk).unwrap();
        }
        if short_second_stream {
            writer.write_audio_to(1, &vec![0.375; 2048]).unwrap();
        }
        writer.finish().unwrap();
        fixture
    }

    fn decoder(&self, stream: usize) -> AudioDecoder {
        AudioDecoder::open(&self.path, Some(stream), RATE, 2).unwrap()
    }

    fn cleanup(self) {
        std::fs::remove_file(&self.path).unwrap();
        std::fs::remove_dir(&self.directory).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_dir(&self.directory);
    }
}

fn window(decoder: &mut AudioDecoder, target: usize) -> Vec<f32> {
    let mut actual = Vec::new();
    while actual.len() < 4096 {
        let mut chunk = decoder
            .next_chunk()
            .unwrap()
            .expect("known source covers the requested window");
        if chunk.trim_before(Time::from_samples(target as i64, RATE), RATE, 2) {
            actual.extend(chunk.samples);
        }
    }
    actual.truncate(4096);
    actual
}

fn mismatch(actual: &[f32], target: usize) -> Option<usize> {
    actual
        .iter()
        .zip(samples(target, actual.len() / 2))
        .position(|(a, b)| *a != b)
}

#[test]
fn pre_cancel_is_not_eof_and_does_not_consume_the_first_packet() {
    let fixture = Fixture::new(false);
    let mut decoder = fixture.decoder(0);
    let cancelled = matches!(
        decoder.next_chunk_interruptible(|| true),
        Err(MediaError::Cancelled)
    );
    let first = decoder.next_chunk().unwrap().unwrap();
    drop(decoder);
    fixture.cleanup();
    assert!(
        cancelled,
        "interruption must be distinguishable from a chunk or EOF"
    );
    assert!(
        mismatch(&first.samples, 0).is_none(),
        "pre-cancel consumed source samples"
    );
}

#[test]
fn interrupted_counted_seek_can_resume_without_losing_samples() {
    let fixture = Fixture::new(false);
    let mut decoder = fixture.decoder(0);
    decoder.seek(Time::from_samples(40_000, RATE)).unwrap();
    let mut calls = 0;
    let result = decoder.next_chunk_interruptible(|| {
        calls += 1;
        calls > 12
    });
    let cancelled = matches!(result, Err(MediaError::Cancelled));
    let actual = window(&mut decoder, 40_000);
    drop(decoder);
    fixture.cleanup();
    assert!(cancelled, "long preroll ignored the interruption request");
    assert_eq!(
        calls, 13,
        "no decoding should continue after a positive predicate"
    );
    assert!(
        mismatch(&actual, 40_000).is_none(),
        "interruption lost or repeated a selected packet"
    );
}

#[test]
fn cancellation_after_packet_submission_preserves_the_queued_frame() {
    let fixture = Fixture::new(false);
    let mut decoder = fixture.decoder(0);
    let mut checks = 0;
    // Allow the first receive attempt and packet read, then interrupt before the
    // next receive. The selected packet must remain inside the codec on resume.
    let cancelled = matches!(
        decoder.next_chunk_interruptible(|| {
            checks += 1;
            checks == 3
        }),
        Err(MediaError::Cancelled)
    );
    let first = decoder.next_chunk().unwrap().unwrap();
    drop(decoder);
    fixture.cleanup();
    assert!(cancelled);
    assert_eq!(checks, 3);
    assert_eq!(first.pts, Time::ZERO);
    assert!(
        mismatch(&first.samples, 0).is_none(),
        "the queued packet was lost"
    );
}

#[test]
fn a_new_forward_or_backward_seek_replaces_interrupted_preroll() {
    let fixture = Fixture::new(false);
    let mut failures = Vec::new();
    for target in [400, 44_000] {
        let mut decoder = fixture.decoder(0);
        decoder.seek(Time::from_samples(40_000, RATE)).unwrap();
        let mut calls = 0;
        let cancelled = matches!(
            decoder.next_chunk_interruptible(|| {
                calls += 1;
                calls > 12
            }),
            Err(MediaError::Cancelled)
        );
        decoder
            .seek(Time::from_samples(target as i64, RATE))
            .unwrap();
        let actual = window(&mut decoder, target);
        if !cancelled || mismatch(&actual, target).is_some() {
            failures.push(target);
        }
    }
    fixture.cleanup();
    assert!(
        failures.is_empty(),
        "replacement seek failed at source positions {failures:?}"
    );
}

#[test]
fn interruption_is_checked_while_skipping_other_stream_packets() {
    let fixture = Fixture::new(true);
    let mut decoder = fixture.decoder(1);
    let first = decoder.next_chunk().unwrap().unwrap();
    assert_eq!(first.samples, vec![0.375; 2048]);
    let mut calls = 0;
    let cancelled = matches!(
        decoder.next_chunk_interruptible(|| {
            calls += 1;
            calls > 5
        }),
        Err(MediaError::Cancelled)
    );
    let clean_eof = decoder.next_chunk().unwrap().is_none();
    drop(decoder);
    fixture.cleanup();
    assert!(cancelled, "packet scanning ignored the request until EOF");
    assert_eq!(calls, 6);
    assert!(clean_eof, "resuming must still reach normal EOF");
}

#[test]
fn a_false_predicate_preserves_every_sample_and_normal_eof() {
    let fixture = Fixture::new(false);
    let mut decoder = fixture.decoder(0);
    let mut actual = Vec::new();
    while let Some(chunk) = decoder.next_chunk_interruptible(|| false).unwrap() {
        actual.extend(chunk.samples);
    }
    let ended = decoder
        .next_chunk_interruptible(|| false)
        .unwrap()
        .is_none();
    drop(decoder);
    fixture.cleanup();
    assert!(ended);
    assert_eq!(actual.len(), FRAMES * 2);
    assert!(mismatch(&actual, 0).is_none());
}

#[test]
fn generated_aac_interruption_preserves_priming_and_tail() {
    let fixture = Fixture::encoded("aac", false);
    let mut reference = fixture.decoder(0);
    let mut expected = Vec::new();
    while let Some(chunk) = reference.next_chunk().unwrap() {
        expected.extend(chunk.samples);
    }
    drop(reference);
    let mut decoder = fixture.decoder(0);
    let mut actual = Vec::new();
    let mut checks = 0;
    let cancelled = loop {
        match decoder.next_chunk_interruptible(|| {
            checks += 1;
            checks > 12
        }) {
            Ok(Some(chunk)) => actual.extend(chunk.samples),
            Ok(None) => break false,
            Err(MediaError::Cancelled) => break true,
            Err(error) => panic!("unexpected decoder error: {error}"),
        }
    };
    while let Some(chunk) = decoder.next_chunk().unwrap() {
        actual.extend(chunk.samples);
    }
    drop(decoder);
    fixture.cleanup();
    assert!(cancelled);
    assert_eq!(actual.len(), expected.len());
    assert!(actual.iter().zip(&expected).all(|(a, b)| a == b));
}
