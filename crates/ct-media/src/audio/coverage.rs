//! Constant-space evidence for a decoded, timestamp-consistent sample sequence.
//! Quantized clocks cannot reveal changes smaller than their timestamp cells.

use ct_model::{Time, time::TICKS_PER_SECOND};
use ffmpeg_next::Rational;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioTimingPrecision {
    Exact,
    QuantizedConsistent,
}

/// Observed output prefix, not proof of original-file completeness or clean EOF.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioTimingEvidence {
    pub origin: Time,
    pub end: Time,
    pub output_frames: u64,
    pub precision: AudioTimingPrecision,
    /// Every accepted nonempty native frame used effective MONO or STEREO layout.
    /// Unknown layouts use the decoder's existing default-layout fallback first.
    /// This describes input channels, independently of output channel conversion.
    pub mono_stereo_only: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AudioTimingError {
    #[error("decoded audio frame has no reported presentation timestamp")]
    MissingTimestamp,
    #[error("audio timing is outside the supported clock or sample grid")]
    InvalidClock,
    #[error("continuous audio timing requires a fixed native sample rate")]
    RateChanged,
    #[error("audio timestamp {actual} does not match counted timestamp {expected}")]
    TimestampMismatch { expected: i64, actual: i64 },
    #[error("mapped audio position does not match the counted native sample")]
    MappedPosition,
    #[error("converted audio position does not match its counted output extent")]
    OutputPosition,
    #[error("continuous timing requires a freshly opened decoder without seeking")]
    SeekUnsupported,
}

type Result<T> = std::result::Result<T, AudioTimingError>;

#[derive(Clone, Copy)]
struct Input {
    origin: Time,
    rate: u32,
    frames: u64,
    precision: AudioTimingPrecision,
    mono_stereo_only: bool,
}

pub(super) struct Coverage {
    time_base: Rational,
    start_ts: i64,
    out_rate: u32,
    input: Option<Input>,
    output_frames: u64,
}

impl Coverage {
    pub(super) fn new(time_base: Rational, start_ts: i64, out_rate: u32) -> Self {
        Self {
            time_base,
            start_ts,
            out_rate,
            input: None,
            output_frames: 0,
        }
    }

    pub(super) fn input(
        &mut self,
        pts: Option<i64>,
        best_effort: Option<i64>,
        mapped: Time,
        rate: u32,
        frames: usize,
        mono_stereo_only: bool,
    ) -> Result<()> {
        if frames == 0 {
            return Ok(());
        }
        let raw = pts
            .filter(|value| crate::timebase::is_valid_ts(*value))
            .ok_or(AudioTimingError::MissingTimestamp)?;
        let (num, den) = (
            i64::from(self.time_base.numerator()),
            i64::from(self.time_base.denominator()),
        );
        if num <= 0 || den <= 0 || !valid_rate(rate) || !valid_rate(self.out_rate) {
            return Err(AudioTimingError::InvalidClock);
        }
        let mut input = self.input.unwrap_or_else(|| Input {
            origin: mapped,
            rate,
            frames: 0,
            mono_stereo_only: true,
            precision: if den % (num * i64::from(rate)) == 0
                && i128::from(mapped.ticks()) * i128::from(rate) % i128::from(TICKS_PER_SECOND) == 0
            {
                AudioTimingPrecision::Exact
            } else {
                AudioTimingPrecision::QuantizedConsistent
            },
        });
        if input.rate != rate {
            return Err(AudioTimingError::RateChanged);
        }
        let expected = offset(input.origin, input.frames, rate)?;
        let timestamp = self.quantize(expected)?;
        for actual in std::iter::once(raw)
            .chain(best_effort.filter(|value| crate::timebase::is_valid_ts(*value)))
        {
            if actual != timestamp {
                return Err(AudioTimingError::TimestampMismatch {
                    expected: timestamp,
                    actual,
                });
            }
        }
        // Match the resampler's nearest-sample rule, including negative half ties.
        // Fine container PTS may round within one native sample without a gap.
        let index = |time: Time| {
            (i128::from(time.ticks()) * i128::from(rate) + i128::from(TICKS_PER_SECOND) / 2)
                .div_euclid(i128::from(TICKS_PER_SECOND))
        };
        if index(mapped) != index(expected) {
            return Err(AudioTimingError::MappedPosition);
        }
        input.frames = input
            .frames
            .checked_add(u64::try_from(frames).map_err(|_| AudioTimingError::InvalidClock)?)
            .ok_or(AudioTimingError::InvalidClock)?;
        offset(input.origin, input.frames, rate)?;
        input.mono_stereo_only &= mono_stereo_only;
        self.input = Some(input);
        Ok(())
    }

    pub(super) fn output(&mut self, pts: Time, end: Time, frames: usize) -> Result<()> {
        let input = self.input.ok_or(AudioTimingError::OutputPosition)?;
        let next = self
            .output_frames
            .checked_add(u64::try_from(frames).map_err(|_| AudioTimingError::InvalidClock)?)
            .ok_or(AudioTimingError::InvalidClock)?;
        if pts != offset(input.origin, self.output_frames, self.out_rate)?
            || end != offset(input.origin, next, self.out_rate)?
        {
            return Err(AudioTimingError::OutputPosition);
        }
        self.output_frames = next;
        Ok(())
    }

    pub(super) fn snapshot(&self) -> Option<AudioTimingEvidence> {
        let input = self.input?;
        if self.output_frames == 0 {
            return None;
        }
        Some(AudioTimingEvidence {
            origin: input.origin,
            end: offset(input.origin, self.output_frames, self.out_rate).ok()?,
            output_frames: self.output_frames,
            precision: input.precision,
            mono_stereo_only: input.mono_stereo_only,
        })
    }

    fn quantize(&self, position: Time) -> Result<i64> {
        let divisor = i128::from(self.time_base.numerator()) * i128::from(TICKS_PER_SECOND);
        let numerator = i128::from(position.ticks()) * i128::from(self.time_base.denominator())
            + i128::from(self.start_ts) * divisor;
        // Quantize in absolute container units; relative rounding then adding
        // the stream origin differs at negative half ties.
        let rounded = if numerator < 0 {
            -((-numerator + divisor / 2) / divisor)
        } else {
            (numerator + divisor / 2) / divisor
        };
        i64::try_from(rounded).map_err(|_| AudioTimingError::InvalidClock)
    }
}

fn valid_rate(rate: u32) -> bool {
    rate > 0 && rate <= i32::MAX as u32 && TICKS_PER_SECOND % i64::from(rate) == 0
}

fn offset(origin: Time, frames: u64, rate: u32) -> Result<Time> {
    if !valid_rate(rate) {
        return Err(AudioTimingError::InvalidClock);
    }
    let ticks = i128::from(origin.ticks())
        + i128::from(frames) * i128::from(TICKS_PER_SECOND / i64::from(rate));
    i64::try_from(ticks)
        .map(Time::from_ticks)
        .map_err(|_| AudioTimingError::InvalidClock)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod boundary_tests;

#[cfg(test)]
mod layout_tests;
