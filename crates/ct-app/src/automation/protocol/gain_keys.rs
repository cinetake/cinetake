//! Bounded saved audio gain keys; no curve sampling, normalization or render claim.
use super::{ClipPoseValue, I64, TransitionEasing, U64};
use serde::{Deserialize, Deserializer, Serialize};
pub const MAX_GAIN_KEYS: usize = 64;
fn required<'de, D: Deserializer<'de>>(d: D) -> Result<Option<ClipPoseValue>, D::Error> {
    Option::<ClipPoseValue>::deserialize(d)
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipGainKey {
    pub time: I64,
    #[serde(deserialize_with = "required")]
    pub value: Option<ClipPoseValue>,
    pub easing: TransitionEasing,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipGainKeys {
    pub key_count: U64,
    pub keys: Vec<ClipGainKey>,
    pub keys_truncated: bool,
}
impl ClipGainKeys {
    pub(in crate::automation) fn from_saved(channel: &ct_model::Animatable<f32>) -> Self {
        Self {
            key_count: U64(channel.keyframes.len() as u64),
            keys: channel
                .keyframes
                .iter()
                .take(MAX_GAIN_KEYS)
                .map(|key| ClipGainKey {
                    time: I64(key.time.ticks()),
                    value: ClipPoseValue::from_saved(key.value),
                    easing: key.easing.into(),
                })
                .collect(),
            keys_truncated: channel.keyframes.len() > MAX_GAIN_KEYS,
        }
    }
}
