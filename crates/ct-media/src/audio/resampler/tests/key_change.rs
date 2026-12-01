//! Frame-key changes use the same retained-frame route as timestamp gaps.

use super::*;
use crate::audio::{AudioChunk, AudioDecoder};
use crate::{AudioSettings, MediaWriter};

#[path = "key_change/precise.rs"]
mod precise;

struct Seed(std::path::PathBuf);

impl Seed {
    fn new() -> Self {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("ct-key-change-{}-{stamp}.wav", std::process::id()));
        let settings = AudioSettings {
            encoder: "pcm_f32le".into(),
            sample_rate: 48_000,
            channels: 2,
            bitrate: None,
        };
        let mut writer = MediaWriter::create(&path, None, Some(&settings), &[]).unwrap();
        writer.write_audio(&[0.0; 128]).unwrap();
        writer.finish().unwrap();
        Self(path)
    }
}

impl Drop for Seed {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn complete(input: &Prepared) -> Vec<f32> {
    let mut converter = Resampler::new(input, 48_000, 2).unwrap();
    let mut frames = Vec::new();
    if let Some(output) = converter.run(input).unwrap() {
        frames.push(output.frame);
    }
    while let Some(output) = converter.flush().unwrap() {
        frames.push(output.frame);
    }
    frames
        .into_iter()
        .flat_map(|frame| {
            let channels = usize::from(frame.channels());
            let values: Vec<_> = frame.data(0)[..frame.samples() * channels * 4]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|bytes| f32::from_ne_bytes(*bytes))
                .collect();
            if channels == 1 {
                values
                    .into_iter()
                    .flat_map(|value| [value, value])
                    .collect::<Vec<_>>()
            } else {
                values
            }
        })
        .collect()
}

fn append(expected_start: &mut usize, samples: &mut Vec<f32>, chunk: AudioChunk) {
    assert_eq!(
        chunk.pts,
        Time::from_samples(*expected_start as i64, 48_000)
    );
    *expected_start += chunk.frames(2);
    samples.extend(chunk.samples);
}

#[test]
fn rate_or_channel_changes_drain_old_tail_before_missing_pts_input_and_survive_cancel() {
    let seed = Seed::new();
    for (rate, channels) in [(44_100, 1), (32_000, 2)] {
        let mut decoder = AudioDecoder::open(&seed.0, None, 48_000, 2).unwrap();
        let mut first = prepared(44_100, 2, 441, Time::ZERO, 0.125);
        first.frame.set_pts(Some(0));
        let expected_old = complete(&first);
        let next = prepared(
            rate,
            channels,
            (rate / 100) as usize,
            Time::from_millis(10),
            0.25,
        );
        let expected_new = complete(&next);
        assert_eq!((expected_old.len(), expected_new.len()), (960, 960));
        let mut actual = Vec::new();
        let mut at = 0;
        append(
            &mut at,
            &mut actual,
            decoder.resample(first.frame).unwrap().unwrap(),
        );
        assert!(at < 480, "an old filter tail is still pending");
        assert_eq!(decoder.next_input_pts, Time::from_millis(10));
        // A frame without PTS must use the input end, not the earlier emitted end.
        assert!(decoder.resample(next.frame).unwrap().is_none());
        assert_eq!(decoder.pending.as_ref().unwrap().pts, Time::from_millis(10));
        assert!(matches!(
            decoder.next_chunk_interruptible(|| true),
            Err(MediaError::Cancelled)
        ));
        assert!(decoder.pending.is_some());
        let tail = decoder.next_chunk().unwrap().unwrap();
        append(&mut at, &mut actual, tail);
        assert_eq!(
            at, 480,
            "the complete old segment arrives before the new frame"
        );
        assert_eq!(actual, expected_old);
        assert!(decoder.pending.is_some());
        assert!(matches!(
            decoder.next_chunk_interruptible(|| true),
            Err(MediaError::Cancelled)
        ));
        assert!(decoder.pending.is_some());
        append(&mut at, &mut actual, decoder.next_chunk().unwrap().unwrap());
        assert!(decoder.pending.is_none());
        // Do not decode the seed WAV: only drain these explicitly supplied frames.
        while let Some(tail) = decoder.drain_segment().unwrap() {
            append(&mut at, &mut actual, tail);
        }
        assert_eq!(at, 960);
        assert_eq!(&actual[960..], expected_new.as_slice());
        assert_eq!(decoder.next_input_pts, Time::from_millis(20));
    }
}

#[test]
fn a_channel_change_preserves_the_known_input_phase_of_coarse_timestamps() {
    let seed = Seed::new();
    let mut decoder = AudioDecoder::open(&seed.0, None, 48_000, 2).unwrap();
    decoder.time_base = ffmpeg_next::Rational::new(1, 1000);
    decoder.clock = crate::audio::clock::DecodeClock::new(decoder.time_base, 0, 48_000);
    let mut first = prepared(44_100, 2, 1024, Time::ZERO, 0.125);
    first.frame.set_pts(Some(0));
    decoder.resample(first.frame).unwrap().unwrap();
    let expected = Time::from_samples(1024, 44_100);
    let mut next = prepared(44_100, 1, 1024, expected, 0.25);
    next.frame.set_pts(Some(23));
    assert!(decoder.resample(next.frame).unwrap().is_none());
    assert_eq!(
        decoder.pending.as_ref().unwrap().pts,
        expected,
        "changing channels cannot reset a known sample clock to rounded container PTS"
    );
}
