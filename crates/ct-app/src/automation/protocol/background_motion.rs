//! Exact saved procedural scalars, not a frame sample or renderer admission.
use super::ClipPoseValue;
use serde::{Deserialize, Deserializer, Serialize};

pub const MAX_BACKGROUND_SPEED_PPM: u64 = 3_000_000;
pub const MIN_BACKGROUND_SCALE_PPM: u64 = 250_000;
pub const MAX_BACKGROUND_SCALE_PPM: u64 = 4_000_000;
pub const MAX_BACKGROUND_ANGLE_MILLIDEGREES: u64 = 360_000;

pub(in crate::automation) fn valid_background_motion(speed: u64, scale: u64, angle: u64) -> bool {
    speed <= MAX_BACKGROUND_SPEED_PPM
        && (MIN_BACKGROUND_SCALE_PPM..=MAX_BACKGROUND_SCALE_PPM).contains(&scale)
        && angle <= MAX_BACKGROUND_ANGLE_MILLIDEGREES
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClipBackgroundMotion {
    None {},
    Saved {
        #[serde(deserialize_with = "required_scalar")]
        speed: Option<ClipPoseValue>,
        #[serde(deserialize_with = "required_scalar")]
        scale: Option<ClipPoseValue>,
        #[serde(deserialize_with = "required_scalar")]
        angle: Option<ClipPoseValue>,
    },
}
fn required_scalar<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<ClipPoseValue>, D::Error> {
    Option::<ClipPoseValue>::deserialize(deserializer)
}
impl ClipBackgroundMotion {
    pub(in crate::automation) fn from_saved(source: &ct_model::ClipSource) -> Self {
        match source {
            ct_model::ClipSource::Background(background) => Self::Saved {
                speed: ClipPoseValue::from_saved(background.speed),
                scale: ClipPoseValue::from_saved(background.scale),
                angle: ClipPoseValue::from_saved(background.angle),
            },
            _ => Self::None {},
        }
    }
}
#[cfg(test)]
#[path = "background_motion/tests.rs"]
mod tests;
