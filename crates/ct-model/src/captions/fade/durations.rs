//! Canonical authored edge durations; edited curves remain authoritative.

use super::CaptionFade;
use crate::{Animatable, Easing, Time};

impl CaptionFade {
    /// Builds explicit linear entry/exit edges on a positive cue duration.
    /// Zero edges have full opacity at that boundary; two zero edges are constant.
    /// Invalid bounds are rejected, never clamped or proportionally rescaled.
    /// The legacy `preset` retains its own visible one-tick default.
    pub fn with_durations(duration: Time, entry: Time, exit: Time) -> Option<Self> {
        if !valid_durations(duration, entry, exit) {
            return None;
        }
        let mut opacity = Animatable::constant(1.0);
        if entry == Time::ZERO && exit == Time::ZERO {
            return Some(Self { opacity });
        }
        opacity.set_at(
            Time::ZERO,
            if entry == Time::ZERO { 1.0 } else { 0.0 },
            true,
        );
        if entry > Time::ZERO {
            opacity.set_at(entry, 1.0, true);
        }
        if exit > Time::ZERO {
            // Validation proves both subtractions stay in 0..=duration.
            opacity.set_at(duration - exit, 1.0, true);
        }
        opacity.set_at(duration, if exit == Time::ZERO { 1.0 } else { 0.0 }, true);
        for key in &mut opacity.keyframes {
            key.easing = Easing::Linear;
        }
        Some(Self { opacity })
    }

    /// Recognizes the complete canonical authored curve without changing it.
    /// Extra keys, outside keys, noncanonical values/easing or an edited base
    /// remain custom, even if they happen to produce the same visible samples.
    pub fn durations(&self, duration: Time) -> Option<(Time, Time)> {
        let keys = &self.opacity.keyframes;
        let (entry, exit) = if keys.is_empty() {
            (Time::ZERO, Time::ZERO)
        } else {
            if !(2..=4).contains(&keys.len()) {
                return None;
            }
            let entry = if keys[0].value == 0.0 {
                keys[1].time
            } else {
                Time::ZERO
            };
            let exit = if keys[keys.len() - 1].value == 0.0 {
                Time(
                    duration
                        .ticks()
                        .checked_sub(keys[keys.len() - 2].time.ticks())?,
                )
            } else {
                Time::ZERO
            };
            (entry, exit)
        };
        let canonical = Self::with_durations(duration, entry, exit)?;
        let exact = self.opacity.value.to_bits() == canonical.opacity.value.to_bits()
            && keys.len() == canonical.opacity.keyframes.len()
            && keys.iter().zip(&canonical.opacity.keyframes).all(|(a, b)| {
                a.time == b.time && a.value.to_bits() == b.value.to_bits() && a.easing == b.easing
            });
        exact.then_some((entry, exit))
    }
}

fn valid_durations(duration: Time, entry: Time, exit: Time) -> bool {
    duration > Time::ZERO
        && entry >= Time::ZERO
        && exit >= Time::ZERO
        && i128::from(entry.ticks()) + i128::from(exit.ticks()) <= i128::from(duration.ticks())
}
