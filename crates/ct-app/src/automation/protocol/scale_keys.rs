//! Raw bounded scale keys, without curve qualification or time sampling.
use super::{ClipPoseValue, I64, MAX_CLIP_SCALE_PPM, MIN_CLIP_SCALE_PPM, TransitionEasing, U64};
use serde::{Deserialize, Deserializer, Serialize};

pub const MAX_SCALE_KEYS: usize = 64;

pub(in crate::automation) fn valid_scale_key_ppm(ppm: u64) -> bool {
    (MIN_CLIP_SCALE_PPM..=MAX_CLIP_SCALE_PPM).contains(&ppm)
}

fn required<'de, D: Deserializer<'de>>(d: D) -> Result<Option<ClipPoseValue>, D::Error> {
    Option::<ClipPoseValue>::deserialize(d)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipScaleKey {
    pub time: I64,
    #[serde(deserialize_with = "required")]
    pub value: Option<ClipPoseValue>,
    pub easing: TransitionEasing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipScaleKeys {
    pub key_count: U64,
    pub keys: Vec<ClipScaleKey>,
    pub keys_truncated: bool,
}

impl ClipScaleKeys {
    pub(in crate::automation) fn from_saved(channel: &ct_model::Animatable<f32>) -> Self {
        Self {
            key_count: U64(channel.keyframes.len() as u64),
            keys: channel
                .keyframes
                .iter()
                .take(MAX_SCALE_KEYS)
                .map(|key| ClipScaleKey {
                    time: I64(key.time.ticks()),
                    value: ClipPoseValue::from_saved(key.value),
                    easing: key.easing.into(),
                })
                .collect(),
            keys_truncated: channel.keyframes.len() > MAX_SCALE_KEYS,
        }
    }
}
