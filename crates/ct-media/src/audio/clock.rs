//! Keep decoded input on its sample clock despite coarse container timestamps.

use ct_model::{Time, time::TICKS_PER_SECOND};
use ffmpeg_next::{Rational, ffi};

use crate::timebase::is_valid_ts;

mod origin;

pub(super) struct DecodeClock {
    time_base: Rational,
    start_ts: i64,
    out_rate: u32,
    /// FFmpeg's next timestamp in decoded-sample units, not output-buffer units.
    last: i64,
    origin: origin::OriginProof,
}

impl DecodeClock {
    pub(super) fn new(time_base: Rational, start_ts: i64, out_rate: u32) -> Self {
        Self {
            time_base,
            start_ts,
            out_rate,
            last: ffi::AV_NOPTS_VALUE,
            origin: origin::OriginProof::new(time_base, start_ts),
        }
    }

    pub(super) fn reset(&mut self) {
        self.reset_rate();
        self.origin.reset();
    }

    /// Reset the native sample counter when the input rate changes.
    pub(super) fn reset_rate(&mut self) {
        self.last = ffi::AV_NOPTS_VALUE;
    }

    /// Whether the last positioned frame proves a source timestamp discontinuity.
    pub(super) fn discontinuity(&self) -> bool {
        self.origin.discontinuity()
    }

    pub(super) fn needs_counted_origin(&self, rate: u32) -> bool {
        // An unknown input rate cannot establish that packet seeking is safe.
        rate == 0
            || rate != self.out_rate
            || (self.time_base.numerator() > 0
                && self.time_base.denominator() > 0
                && i64::from(self.time_base.numerator()) * i64::from(rate)
                    > i64::from(self.time_base.denominator()))
    }

    pub(super) fn position(
        &mut self,
        timestamp: Option<i64>,
        rate: u32,
        frames: usize,
        fallback: Time,
    ) -> Time {
        let mapped = self.raw_position(timestamp, rate, frames, fallback);
        if self.out_rate == 0 || self.out_rate > i32::MAX as u32 {
            self.origin.reset();
            return mapped;
        }
        self.origin.position(timestamp, rate, frames, mapped)
    }

    fn raw_position(
        &mut self,
        timestamp: Option<i64>,
        rate: u32,
        frames: usize,
        fallback: Time,
    ) -> Time {
        // A decoder frame with no samples cannot establish or move a clock.
        if frames == 0 {
            return fallback;
        }
        let (num, den) = (self.time_base.numerator(), self.time_base.denominator());
        let (Ok(rate), Ok(out_rate), Ok(duration)) = (
            i32::try_from(rate),
            i32::try_from(self.out_rate),
            i32::try_from(frames),
        ) else {
            self.reset_rate();
            return fallback;
        };
        if num <= 0 || den <= 0 || rate <= 0 || out_rate <= 0 {
            self.reset_rate();
            return fallback;
        }
        let timestamp = timestamp.filter(|ts| is_valid_ts(*ts));
        let raw = timestamp.and_then(|ts| ts.checked_sub(self.start_ts));
        let raw_time = raw.and_then(|ts| checked_time(ts, num, den));
        if timestamp.is_some() && raw_time.is_none() {
            self.reset_rate();
            return fallback;
        }
        if i64::from(num) * i64::from(rate) <= i64::from(den) {
            // Preserve the raw mapping here. The independent origin proof may
            // then recover an exact counted position from its quantized PTS.
            self.reset_rate();
            return raw_time.unwrap_or(fallback);
        }
        let sample = if let Some(raw) = raw {
            // av_rescale_delta forms doubled timestamp bounds internally. Limit
            // both its timestamp and decoded-sample domains before entering FFI.
            const LIMIT: i128 = i64::MAX as i128 / 16;
            let bounds = (i128::from(raw).abs() + 1) * i128::from(num) * i128::from(rate)
                / i128::from(den)
                + i128::from(duration);
            if i128::from(raw).abs() > LIMIT
                || bounds > LIMIT
                || (is_valid_ts(self.last) && i128::from(self.last).abs() > LIMIT)
            {
                self.reset_rate();
                return fallback;
            }
            let samples = ffi::AVRational { num: 1, den: rate };
            // SAFETY: positive rationals and duration are checked above. The
            // exclusively owned state starts at AV_NOPTS_VALUE; bounded inputs
            // keep FFmpeg's intermediate timestamp arithmetic representable.
            unsafe {
                ffi::av_rescale_delta(
                    self.time_base.into(),
                    raw,
                    samples,
                    duration,
                    &mut self.last,
                    samples,
                )
            }
        } else if is_valid_ts(self.last) {
            let at = self.last;
            let Some(next) = self.last.checked_add(i64::from(duration)) else {
                self.reset_rate();
                return fallback;
            };
            self.last = next;
            at
        } else {
            return fallback;
        };
        if let Some(time) = checked_time(sample, 1, rate) {
            time
        } else {
            self.reset_rate();
            fallback
        }
    }
}

/// Reject corrupt metadata rather than wrap project ticks during conversion.
fn checked_time(value: i64, num: i32, den: i32) -> Option<Time> {
    let ticks = i128::from(value) * i128::from(num) * i128::from(TICKS_PER_SECOND);
    let limit = i128::from(i64::MAX - 1) * i128::from(den);
    (ticks.abs() <= limit).then(|| Time::from_rational(value, i64::from(num), i64::from(den)))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod provenance_tests;
