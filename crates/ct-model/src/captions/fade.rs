//! Cue-local opacity using the existing piecewise-linear animation primitive.

use crate::{Animatable, Easing, Time};
use serde::{Deserialize, Serialize};

mod durations;
mod usage;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaptionFade {
    pub opacity: Animatable<f32>,
}

impl CaptionFade {
    /// A 200 ms entry/exit preset, shortened symmetrically for short cues.
    /// A one-tick (or invalid nonpositive) length stays visible rather than
    /// generating coincident opacity knots. Cue timing is validated separately.
    pub fn preset(duration: Time) -> Self {
        let mut opacity = Animatable::constant(1.0);
        let edge = Time((duration.ticks() / 2).min(Time::from_millis(200).ticks()));
        if edge > Time::ZERO {
            for (time, value) in [
                (Time::ZERO, 0.0),
                (edge, 1.0),
                (duration - edge, 1.0),
                (duration, 0.0),
            ] {
                opacity.set_at(time, value, true);
            }
            for key in &mut opacity.keyframes {
                key.easing = Easing::Linear;
            }
        }
        Self { opacity }
    }

    /// Samples local time; cue membership and layout remain the caller's job.
    pub fn opacity_at(&self, local: Time) -> f32 {
        let keys = &self.opacity.keyframes;
        let next = keys.partition_point(|key| key.time <= local);
        let value = if keys.is_empty() {
            self.opacity.value
        } else if next == 0 {
            keys[0].value
        } else if next == keys.len() || keys[next - 1].easing == Easing::Hold {
            keys[next - 1].value
        } else {
            let left = &keys[next - 1];
            let right = &keys[next];
            let offset = i128::from(local.ticks()) - i128::from(left.time.ticks());
            let span = i128::from(right.time.ticks()) - i128::from(left.time.ticks());
            let progress = (offset as f64 / span as f64) as f32;
            left.value + (right.value - left.value) * progress
        };
        if value.is_finite() {
            value.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Negative keys are legal after trims. This first fade representation uses
    /// only linear segments and exact holds; no nonlinear remap promise is made.
    pub fn validate(&self) -> Result<(), &'static str> {
        let valid = |value: f32| value.is_finite() && (0.0..=1.0).contains(&value);
        if !valid(self.opacity.value)
            || self.opacity.keyframes.iter().any(|key| {
                !valid(key.value) || !matches!(key.easing, Easing::Linear | Easing::Hold)
            })
            || self
                .opacity
                .keyframes
                .windows(2)
                .any(|keys| keys[0].time >= keys[1].time)
        {
            return Err("invalid caption fade curve");
        }
        Ok(())
    }

    pub fn split_at(&mut self, local: Time) {
        if self.opacity.keyframes.iter().any(|key| key.time == local) {
            return;
        }
        let value = self.opacity_at(local);
        let easing = self
            .opacity
            .keyframes
            .iter()
            .rev()
            .find(|key| key.time < local)
            .map_or(Easing::Linear, |key| key.easing);
        self.opacity.set_at(local, value, true);
        if let Some(key) = self
            .opacity
            .keyframes
            .iter_mut()
            .find(|key| key.time == local)
        {
            key.easing = easing;
        }
    }

    /// Retains outside keys so extending a trimmed cue can restore its phase.
    /// Coordinates outside the time representation saturate; coincident keys
    /// retain the later value. Ordinary edits preserve all original keys.
    pub fn shift(&mut self, delta: Time) {
        self.map_times(|time| {
            Time(
                (i128::from(time.ticks()) + i128::from(delta.ticks()))
                    .clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64,
            )
        });
    }

    /// The caller supplies an overflow-safe monotonic map; coincident keys
    /// retain the later value. Sampling uses wide differences for extreme spans.
    pub fn map_times(&mut self, map: impl Fn(Time) -> Time) {
        self.opacity.map_times(map);
    }

    pub fn held_at(&self, local: Time) -> Self {
        Self {
            opacity: Animatable::constant(self.opacity_at(local)),
        }
    }
}
