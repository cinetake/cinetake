//! A device clock is coarser than a sample clock; preserve one fractional origin.

use std::time::Instant;

use ct_model::Time;

#[derive(Debug, Default)]
pub(super) struct CaptureSampleGrid(Option<Anchor>);

#[derive(Debug)]
struct Anchor {
    interval: Instant,
    first: Instant,
    sample: i64,
}

impl CaptureSampleGrid {
    pub(super) fn align(&mut self, interval: Instant, first: Instant, at: Time, rate: u32) -> Time {
        if self
            .0
            .as_ref()
            .is_none_or(|anchor| anchor.interval != interval)
        {
            self.0 = Some(Anchor {
                interval,
                first,
                sample: at.to_samples(rate),
            });
        }
        let anchor = self.0.as_ref().expect("capture interval was anchored");
        let delta = if first >= anchor.first {
            Time::from_seconds(first.duration_since(anchor.first).as_secs_f64())
        } else {
            Time::ZERO - Time::from_seconds(anchor.first.duration_since(first).as_secs_f64())
        };
        // Round the relative device displacement, not each absolute timestamp.
        // This preserves real one-sample gaps/overlaps even at half-sample phases.
        let sample = anchor.sample + delta.to_rational(1, i64::from(rate));
        Time::from_samples(sample, rate)
    }
}
