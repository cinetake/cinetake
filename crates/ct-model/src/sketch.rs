//! Drawing progress of sketch annotations, kept in clip-relative time.

use serde::{Deserialize, Serialize};

use crate::{Animatable, Easing, Keyframe, Time};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sketch {
    pub progress: Animatable<f32>,
}

impl Default for Sketch {
    fn default() -> Self {
        Self::new(Time::from_millis(1000))
    }
}

impl Sketch {
    pub fn new(duration: Time) -> Self {
        Self {
            progress: Animatable {
                value: 0.0,
                keyframes: vec![
                    Keyframe {
                        time: Time::ZERO,
                        value: 0.0,
                        easing: Easing::Linear,
                    },
                    Keyframe {
                        time: duration.max(Time::from_millis(1)),
                        value: 1.0,
                        easing: Easing::Linear,
                    },
                ],
            },
        }
    }

    pub fn at(&self, local: Time) -> f32 {
        self.progress.at(local).clamp(0.0, 1.0)
    }

    /// Drawing duration as shown in the properties panel. Baked drawings have no
    /// duration; setting one starts a fresh drawing from the beginning of the clip.
    pub fn duration(&self) -> Time {
        match (
            self.progress.keyframes.first(),
            self.progress.keyframes.last(),
        ) {
            (Some(first), Some(last)) => last.time - first.time,
            _ => Time::ZERO,
        }
    }

    pub fn set_duration(&mut self, duration: Time) {
        let duration = duration.max(Time::from_millis(1));
        let old = self.duration();
        if old <= Time::ZERO {
            *self = Self::new(duration);
        } else {
            let start = self.progress.keyframes[0].time;
            self.progress.map_times(|t| {
                start
                    + Time(
                        ((t - start).ticks() as i128 * duration.ticks() as i128
                            / old.ticks() as i128) as i64,
                    )
            });
        }
    }
}
