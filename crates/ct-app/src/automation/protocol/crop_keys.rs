//! Bounded raw saved crop rectangles; observation does not admit a curve for editing.
use super::{ClipPoseValue, Edit, I64, TransitionEasing, U64, valid_clip_crop_ppm};
use serde::{Deserialize, Serialize};

pub const MAX_CROP_KEYS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipCropKey {
    pub time: I64,
    /// Required four-edge array; each nonfinite saved edge is independently null.
    pub value: [Option<ClipPoseValue>; 4],
    pub easing: TransitionEasing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipCropKeys {
    pub key_count: U64,
    pub keys: Vec<ClipCropKey>,
    pub keys_truncated: bool,
}

impl ClipCropKeys {
    pub(in crate::automation) fn from_saved(channel: &ct_model::Animatable<[f32; 4]>) -> Self {
        Self {
            key_count: U64(channel.keyframes.len() as u64),
            keys: channel
                .keyframes
                .iter()
                .take(MAX_CROP_KEYS)
                .map(|key| ClipCropKey {
                    time: I64(key.time.ticks()),
                    value: key.value.map(ClipPoseValue::from_saved),
                    easing: key.easing.into(),
                })
                .collect(),
            keys_truncated: channel.keyframes.len() > MAX_CROP_KEYS,
        }
    }
}

/// Narrow domain validation for these new edits only; old crop bounds stay exact.
pub(in crate::automation) fn valid_crop_key_edit(edit: &Edit) -> bool {
    match edit {
        Edit::UpsertClipCropKey {
            clip,
            time,
            left_ppm,
            top_ppm,
            right_ppm,
            bottom_ppm,
        } => {
            clip.0 > 0
                && time.0 >= 0
                && valid_clip_crop_ppm([left_ppm.0, top_ppm.0, right_ppm.0, bottom_ppm.0])
        }
        Edit::RemoveClipCropKey { clip, time } | Edit::SetClipCropKeyEasing { clip, time, .. } => {
            clip.0 > 0 && time.0 >= 0
        }
        _ => true,
    }
}
