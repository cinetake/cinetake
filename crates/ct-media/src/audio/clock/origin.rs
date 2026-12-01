//! Preserve only input origins established by an exactly represented sample grid.

use ct_model::{Time, time::TICKS_PER_SECOND};
use ffmpeg_next::Rational;

use crate::timebase::is_valid_ts;

#[derive(Default)]
enum State {
    #[default]
    Initial,
    Counted {
        end: Time,
        rate: u32,
    },
    Unknown,
}

pub(super) struct OriginProof {
    time_base: Rational,
    start_ts: i64,
    state: State,
    discontinuity: bool,
}

impl OriginProof {
    pub(super) fn new(time_base: Rational, start_ts: i64) -> Self {
        Self {
            time_base,
            start_ts,
            state: State::Initial,
            discontinuity: false,
        }
    }

    pub(super) fn reset(&mut self) {
        self.state = State::Initial;
        self.discontinuity = false;
    }

    pub(super) fn discontinuity(&self) -> bool {
        self.discontinuity
    }

    pub(super) fn position(
        &mut self,
        timestamp: Option<i64>,
        rate: u32,
        frames: usize,
        mapped: Time,
    ) -> Time {
        self.discontinuity = false;
        if frames == 0 {
            return mapped;
        }
        let (num, den) = (
            i64::from(self.time_base.numerator()),
            i64::from(self.time_base.denominator()),
        );
        if num <= 0
            || den <= 0
            || rate == 0
            || rate > i32::MAX as u32
            || frames > i32::MAX as usize
            || TICKS_PER_SECOND % i64::from(rate) != 0
            || num * i64::from(rate) > den
        {
            self.state = State::Unknown;
            return mapped;
        }
        let timestamp = timestamp.filter(|ts| is_valid_ts(*ts));
        let relative = timestamp.and_then(|ts| ts.checked_sub(self.start_ts));
        if timestamp.is_some() && relative.is_none() {
            self.state = State::Unknown;
            return mapped;
        }
        if relative.is_some_and(|raw| {
            let ticks = i128::from(raw) * i128::from(num) * i128::from(TICKS_PER_SECOND);
            ticks.abs() > i128::from(i64::MAX - 1) * i128::from(den)
        }) {
            self.state = State::Unknown;
            return mapped;
        }
        let candidate = match self.state {
            State::Initial => {
                self.state = State::Unknown;
                let Some(raw) = relative else { return mapped };
                let sample = i128::from(raw) * i128::from(num) * i128::from(rate);
                let ticks = i128::from(raw) * i128::from(num) * i128::from(TICKS_PER_SECOND);
                // A first quantized/nonintegral input grid cannot establish phase.
                if den % (num * i64::from(rate)) != 0
                    || sample % i128::from(den) != 0
                    || ticks % i128::from(den) != 0
                    || ticks / i128::from(den) != i128::from(mapped.ticks())
                {
                    return mapped;
                }
                mapped
            }
            State::Counted {
                end,
                rate: previous,
            } => {
                // Keep the coarse legacy clock, including equal-resolution new
                // rates. This proof extension is only for finer container PTS.
                if previous != rate && num * i64::from(rate) >= den {
                    self.state = State::Unknown;
                    return mapped;
                }
                let Some(expected) = self.quantize(end) else {
                    self.state = State::Unknown;
                    return mapped;
                };
                if timestamp.is_some_and(|actual| actual != expected) {
                    self.state = State::Unknown;
                    self.discontinuity = true;
                    return mapped;
                }
                end
            }
            State::Unknown => return mapped,
        };
        let duration = (frames as i64) * (TICKS_PER_SECOND / i64::from(rate));
        let Some(end) = candidate.ticks().checked_add(duration) else {
            self.state = State::Unknown;
            return mapped;
        };
        self.state = State::Counted {
            end: Time::from_ticks(end),
            rate,
        };
        candidate
    }

    fn quantize(&self, relative: Time) -> Option<i64> {
        let denominator = i128::from(self.time_base.numerator()) * i128::from(TICKS_PER_SECOND);
        let numerator = i128::from(relative.ticks()) * i128::from(self.time_base.denominator())
            + i128::from(self.start_ts) * denominator;
        // Match nearest-away-from-zero rounding in absolute container units.
        // Rounding relative time before adding start_ts changes negative half ties.
        let rounded = if numerator < 0 {
            -((-numerator + denominator / 2) / denominator)
        } else {
            (numerator + denominator / 2) / denominator
        };
        i64::try_from(rounded).ok()
    }
}
