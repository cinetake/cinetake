//! Bounded saved rotation keys; no curve sampling, normalization or render claim.
use super::{ClipPoseValue, I64, MAX_CLIP_ROTATION_MILLIDEGREES, TransitionEasing, U64};
use serde::{Deserialize, Deserializer, Serialize};
pub const MAX_ROTATION_KEYS: usize = 64;
pub(in crate::automation) fn valid_rotation_key_value(millidegrees: i64) -> bool {
    (-MAX_CLIP_ROTATION_MILLIDEGREES..=MAX_CLIP_ROTATION_MILLIDEGREES).contains(&millidegrees)
}
fn required<'de, D: Deserializer<'de>>(d: D) -> Result<Option<ClipPoseValue>, D::Error> {
    Option::<ClipPoseValue>::deserialize(d)
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipRotationKey {
    pub time: I64,
    #[serde(deserialize_with = "required")]
    pub value: Option<ClipPoseValue>,
    pub easing: TransitionEasing,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipRotationKeys {
    pub key_count: U64,
    pub keys: Vec<ClipRotationKey>,
    pub keys_truncated: bool,
}
impl ClipRotationKeys {
    pub(in crate::automation) fn from_saved(channel: &ct_model::Animatable<f32>) -> Self {
        Self {
            key_count: U64(channel.keyframes.len() as u64),
            keys: channel
                .keyframes
                .iter()
                .take(MAX_ROTATION_KEYS)
                .map(|key| ClipRotationKey {
                    time: I64(key.time.ticks()),
                    value: ClipPoseValue::from_saved(key.value),
                    easing: key.easing.into(),
                })
                .collect(),
            keys_truncated: channel.keyframes.len() > MAX_ROTATION_KEYS,
        }
    }
}
