//! Audio peak overviews for drawing waveforms on the timeline.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::audio::{AudioChunk, AudioDecoder};
use crate::error::{MediaError, Result};

/// Sample rate used for analysis; peaks do not need full bandwidth.
const ANALYSIS_RATE: u32 = 16_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Waveform {
    pub buckets_per_second: u32,
    /// Absolute peak per bucket, 0 (silence) ..= 255 (full scale).
    pub peaks: Vec<u8>,
}

/// Computes peak values of an audio stream (mixed to mono).
///
/// `cancel` is polled regularly so that long files can be abandoned when the user
/// removes the media item.
pub fn waveform(
    path: &Path,
    stream_index: Option<usize>,
    buckets_per_second: u32,
    cancel: &AtomicBool,
) -> Result<Waveform> {
    let mut decoder = AudioDecoder::open(path, stream_index, ANALYSIS_RATE, 1)?;
    let mut peaks = Peaks::new((ANALYSIS_RATE / buckets_per_second.max(1)).max(1) as usize);
    while let Some(chunk) = decoder.next_chunk()? {
        if cancel.load(Ordering::Relaxed) {
            return Err(MediaError::Cancelled);
        }
        peaks.place(&chunk)?;
    }
    Ok(Waveform {
        buckets_per_second,
        peaks: peaks.finish(),
    })
}

/// Longest source time a waveform covers, including timestamp gaps.
const MAX_SECONDS: i64 = 48 * 3600;

/// Peaks indexed by source time, the way playback places the same chunks: a
/// timestamp gap is silence, audio already covered (or before zero) is dropped.
struct Peaks {
    bucket_len: usize,
    peaks: Vec<u8>,
    current: f32,
    filled: usize,
    /// Mono samples placed so far, including silence.
    position: i64,
}

impl Peaks {
    fn new(bucket_len: usize) -> Self {
        Self {
            bucket_len,
            peaks: Vec::new(),
            current: 0.0,
            filled: 0,
            position: 0,
        }
    }

    fn place(&mut self, chunk: &AudioChunk) -> Result<()> {
        let start = chunk.pts.to_rational(1, i64::from(ANALYSIS_RATE));
        if start > MAX_SECONDS * i64::from(ANALYSIS_RATE) {
            return Err(MediaError::Unsupported(
                "audio timestamps exceed the waveform length limit".into(),
            ));
        }
        let mut samples = chunk.samples.as_slice();
        if start > self.position {
            self.silence((start - self.position) as usize);
        } else {
            let covered = usize::try_from(self.position - start).unwrap_or(usize::MAX);
            samples = &samples[covered.min(samples.len())..];
        }
        for sample in samples {
            self.current = self.current.max(sample.abs());
            self.filled += 1;
            if self.filled == self.bucket_len {
                self.peaks.push(to_u8(self.current));
                self.current = 0.0;
                self.filled = 0;
            }
        }
        self.position += samples.len() as i64;
        Ok(())
    }

    /// Silence leaves the running peak unchanged; whole buckets are pushed at once.
    fn silence(&mut self, count: usize) {
        self.position += count as i64;
        let room = self.bucket_len - self.filled;
        if count < room {
            self.filled += count;
            return;
        }
        self.peaks.push(to_u8(self.current));
        self.current = 0.0;
        let rest = count - room;
        self.peaks
            .resize(self.peaks.len() + rest / self.bucket_len, to_u8(0.0));
        self.filled = rest % self.bucket_len;
    }

    fn finish(mut self) -> Vec<u8> {
        if self.filled > 0 {
            self.peaks.push(to_u8(self.current));
        }
        self.peaks
    }
}

fn to_u8(peak: f32) -> u8 {
    (peak.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_model::Time;

    fn chunk(pts: Time, samples: Vec<f32>) -> AudioChunk {
        AudioChunk { pts, samples }
    }

    #[test]
    fn gaps_are_silent_buckets_and_overlaps_are_dropped() {
        // 10 samples per bucket at 16 kHz = 1600 buckets per second.
        let mut peaks = Peaks::new(10);
        peaks.place(&chunk(Time::ZERO, vec![0.5; 20])).unwrap();
        // A 30-sample gap after the first two buckets.
        peaks
            .place(&chunk(Time::from_samples(50, ANALYSIS_RATE), vec![1.0; 10]))
            .unwrap();
        // Overlaps the previous chunk by 5 samples: only its last 5 count.
        peaks
            .place(&chunk(
                Time::from_samples(55, ANALYSIS_RATE),
                [vec![0.0; 5], vec![0.25; 5]].concat(),
            ))
            .unwrap();
        let expected = [128, 128, 0, 0, 0, 255, 64];
        assert_eq!(peaks.finish(), expected);
    }

    #[test]
    fn audio_before_zero_is_dropped_and_a_late_start_is_leading_silence() {
        let mut early = Peaks::new(10);
        early
            .place(&chunk(
                -Time::from_samples(10, ANALYSIS_RATE),
                [vec![1.0; 10], vec![0.5; 10]].concat(),
            ))
            .unwrap();
        assert_eq!(early.finish(), [128]);
        let mut late = Peaks::new(10);
        late.place(&chunk(Time::from_samples(25, ANALYSIS_RATE), vec![1.0; 10]))
            .unwrap();
        // Samples 25..35 straddle buckets 2 and 3.
        assert_eq!(late.finish(), [0, 0, 255, 255]);
    }

    #[test]
    fn corrupt_far_future_timestamps_do_not_allocate_their_gap() {
        let mut peaks = Peaks::new(160);
        assert!(
            peaks
                .place(&chunk(Time::from_seconds(1.0e7), vec![1.0; 4]))
                .is_err()
        );
        assert!(peaks.finish().is_empty());
    }
}
