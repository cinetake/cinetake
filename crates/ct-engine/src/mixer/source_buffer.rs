//! One decoded chunk, consumed at its own source position before fetching another.

use std::collections::VecDeque;

use ct_media::{AudioChunk, MediaError};

use super::checked::CheckedMixError;
use super::{interrupt::RenderControl, nearest_sample};

#[derive(Default)]
pub(super) struct SourceBuffer {
    start: i64,
    samples: VecDeque<f32>,
    exhausted: bool,
}

#[cfg(test)]
mod tests;

impl SourceBuffer {
    /// The opt-in reader counts real PCM transferred to this exact source window.
    /// Unlike the tolerant path it never truncates malformed stereo payloads.
    pub(super) fn read_checked(
        &mut self,
        start: i64,
        out: &mut [f32],
        rate: u32,
        control: &RenderControl<'_>,
        mut next: impl FnMut() -> Result<Option<AudioChunk>, CheckedMixError>,
    ) -> Result<usize, CheckedMixError> {
        out.fill(0.0);
        let frames = out.len() / 2;
        let mut written = 0;
        let mut copied = 0;
        let mut cursor = start;
        while written < frames {
            if control.poll() {
                out.fill(0.0);
                return Err(CheckedMixError::Interrupted);
            }
            if cursor < 0 {
                let silent = cursor.saturating_neg().min((frames - written) as i64) as usize;
                written += silent;
                cursor += silent as i64;
                continue;
            }
            if self.samples.is_empty() {
                if self.exhausted {
                    break;
                }
                match next() {
                    Ok(Some(chunk)) => {
                        if chunk.samples.is_empty() || !chunk.samples.len().is_multiple_of(2) {
                            self.exhausted = true;
                            return Err(CheckedMixError::MalformedSource);
                        }
                        let rounded = chunk
                            .pts
                            .ticks()
                            .checked_add(
                                ct_model::Time::from_rational(1, 1, 2 * i64::from(rate)).ticks(),
                            )
                            .ok_or(CheckedMixError::PositionOverflow)?;
                        self.start = ct_model::Time(rounded).to_samples(rate);
                        self.samples = chunk.samples.into();
                        continue;
                    }
                    Ok(None) => {
                        self.exhausted = true;
                        break;
                    }
                    Err(error) => {
                        self.exhausted = true;
                        return Err(error);
                    }
                }
            }
            if self.start < cursor {
                let skip = cursor
                    .saturating_sub(self.start)
                    .min((self.samples.len() / 2) as i64) as usize;
                self.samples.drain(..skip * 2);
                self.start += skip as i64;
                continue;
            }
            if self.start > cursor {
                let silent = self
                    .start
                    .saturating_sub(cursor)
                    .min((frames - written) as i64) as usize;
                written += silent;
                cursor += silent as i64;
                continue;
            }
            let count = (self.samples.len() / 2).min(frames - written);
            for sample in &mut out[written * 2..(written + count) * 2] {
                *sample = self
                    .samples
                    .pop_front()
                    .expect("bounded by buffered frames");
            }
            written += count;
            copied += count;
            cursor += count as i64;
            self.start = cursor;
        }
        Ok(copied)
    }

    /// Reads monotonically advancing stereo windows. Gaps occupy only the caller's
    /// zeroed output; even a far-future chunk never allocates the intervening silence.
    pub(super) fn read_from(
        &mut self,
        start: i64,
        out: &mut [f32],
        rate: u32,
        control: &RenderControl<'_>,
        mut next: impl FnMut() -> ct_media::Result<Option<AudioChunk>>,
    ) -> ct_media::Result<()> {
        out.fill(0.0);
        let frames = out.len() / 2;
        let mut written = 0;
        let mut cursor = start;
        while written < frames {
            if control.poll() {
                out.fill(0.0);
                return Err(MediaError::Cancelled);
            }
            if cursor < 0 {
                let silent = cursor.saturating_neg().min((frames - written) as i64) as usize;
                written += silent;
                cursor += silent as i64;
                continue;
            }
            if self.samples.is_empty() {
                if self.exhausted {
                    break;
                }
                match next() {
                    Ok(Some(mut chunk)) => {
                        self.start = nearest_sample(chunk.pts, rate);
                        // Decoder output is stereo. Ignore a malformed final scalar
                        // instead of leaving a nonempty buffer that cannot advance.
                        chunk.samples.truncate(chunk.samples.len() / 2 * 2);
                        // A corrupt float source may hold infinities or NaN: they
                        // play as silence instead of leaving the compressor, ducking
                        // and limiter states NaN for the rest of the clip.
                        for sample in &mut chunk.samples {
                            if !sample.is_finite() {
                                *sample = 0.0;
                            }
                        }
                        self.samples = chunk.samples.into();
                        continue;
                    }
                    Ok(None) => {
                        self.exhausted = true;
                        break;
                    }
                    Err(MediaError::Cancelled) => {
                        out.fill(0.0);
                        return Err(MediaError::Cancelled);
                    }
                    Err(error) => {
                        self.exhausted = true;
                        return Err(error);
                    }
                }
            }
            if self.start < cursor {
                // Earlier audio owns overlapping time. Trim against the exact
                // consumed cursor, never the beginning of an older queued chunk.
                let skip = cursor
                    .saturating_sub(self.start)
                    .min((self.samples.len() / 2) as i64) as usize;
                self.samples.drain(..skip * 2);
                self.start += skip as i64;
                continue;
            }
            if self.start > cursor {
                let silent = self
                    .start
                    .saturating_sub(cursor)
                    .min((frames - written) as i64) as usize;
                written += silent;
                cursor += silent as i64;
                continue;
            }
            let count = (self.samples.len() / 2).min(frames - written);
            for sample in &mut out[written * 2..(written + count) * 2] {
                *sample = self
                    .samples
                    .pop_front()
                    .expect("bounded by buffered frames");
            }
            written += count;
            cursor += count as i64;
            self.start = cursor;
        }
        Ok(())
    }
}
