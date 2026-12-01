//! Shared source-time placement for captured audio, with bounded gap writes.

use std::time::Duration;

use ct_media::{MediaError, MediaWriter};
use ct_model::Time;

use super::audio_grid::CaptureSampleGrid;
use crate::{RecordingClock, audio::AudioBlock};

#[derive(Debug)]
pub(crate) struct AudioTrack {
    rate: u32,
    written: i64,
    captured: CaptureSampleGrid,
}

impl AudioTrack {
    pub(crate) fn frames(&self) -> i64 {
        self.written
    }

    pub(crate) fn new(rate: u32) -> Self {
        Self {
            rate,
            written: 0,
            captured: CaptureSampleGrid::default(),
        }
    }

    pub(crate) fn write_at(
        &mut self,
        writer: &mut MediaWriter,
        index: usize,
        start: Time,
        samples: &[f32],
    ) -> Result<(), MediaError> {
        if !samples.len().is_multiple_of(2) {
            return Err(MediaError::Unsupported(
                "recording audio is not interleaved stereo".into(),
            ));
        }
        let start = start.to_samples(self.rate);
        self.write_silence(writer, index, start.max(0))?;
        let skip = (self.written - start).max(0) as usize;
        let skip = skip.min(samples.len() / 2);
        let samples = &samples[skip * 2..];
        writer.write_audio_to(index, samples)?;
        self.written += (samples.len() / 2) as i64;
        Ok(())
    }

    pub(crate) fn write_captured(
        &mut self,
        writer: &mut MediaWriter,
        index: usize,
        clock: &RecordingClock,
        block: &AudioBlock,
    ) -> Result<(), MediaError> {
        if !block.samples.len().is_multiple_of(2) {
            return Err(MediaError::Unsupported(
                "recording audio is not interleaved stereo".into(),
            ));
        }
        let rate = self.rate;
        let frames = block.samples.len() / 2;
        let duration = Duration::from_secs_f64(frames as f64 / f64::from(rate));
        let start = block
            .received
            .checked_sub(duration)
            .unwrap_or(block.received);
        for (range, at, interval, limit) in clock.active_ranges(start, block.received) {
            let sample = |instant: std::time::Instant| {
                ((instant.duration_since(start).as_secs_f64() * f64::from(rate)).round() as usize)
                    .min(frames)
            };
            let first = sample(range.start);
            let mut end = sample(range.end);
            if first == end {
                continue;
            }
            let first_sample = start + Duration::from_secs_f64(first as f64 / f64::from(rate));
            let aligned = self.captured.align(interval, first_sample, at, rate);
            if let Some(limit) = limit {
                // Quantized alignment must not round a closed pause/Stop up.
                let allowed = (limit.to_samples(rate) - aligned.to_samples(rate)).max(0) as usize;
                end = end.min(first + allowed);
            }
            if first == end {
                continue;
            }
            self.write_at(writer, index, aligned, &block.samples[first * 2..end * 2])?;
        }
        Ok(())
    }

    pub(crate) fn pad_until(
        &mut self,
        writer: &mut MediaWriter,
        index: usize,
        end: Time,
    ) -> Result<(), MediaError> {
        self.write_silence(writer, index, end.to_samples(self.rate).max(0))
    }

    fn write_silence(
        &mut self,
        writer: &mut MediaWriter,
        index: usize,
        until: i64,
    ) -> Result<(), MediaError> {
        const SILENCE: [f32; 4096] = [0.0; 4096];
        while self.written < until {
            let frames = (until - self.written).min(2048) as usize;
            writer.write_audio_to(index, &SILENCE[..frames * 2])?;
            self.written += frames as i64;
        }
        Ok(())
    }
}
