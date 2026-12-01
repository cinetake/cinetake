//! Raw bounded saved position keys; observation does not admit an edit.
use super::{ClipPoseValue, Edit, I64, MAX_CLIP_POSITION_MILLIPIXELS, TransitionEasing, U64};
use serde::{Deserialize, Deserializer, Serialize};

pub const MAX_POSITION_KEYS: usize = 64;

fn required<'de, D: Deserializer<'de>>(d: D) -> Result<[Option<ClipPoseValue>; 2], D::Error> {
    <[Option<ClipPoseValue>; 2]>::deserialize(d)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipPositionKey {
    pub time: I64,
    #[serde(deserialize_with = "required")]
    pub value: [Option<ClipPoseValue>; 2],
    pub easing: TransitionEasing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipPositionKeys {
    pub key_count: U64,
    pub keys: Vec<ClipPositionKey>,
    pub keys_truncated: bool,
}

impl ClipPositionKeys {
    pub(in crate::automation) fn from_saved(channel: &ct_model::Animatable<[f32; 2]>) -> Self {
        Self {
            key_count: U64(channel.keyframes.len() as u64),
            keys: channel
                .keyframes
                .iter()
                .take(MAX_POSITION_KEYS)
                .map(|key| ClipPositionKey {
                    time: I64(key.time.ticks()),
                    value: key.value.map(ClipPoseValue::from_saved),
                    easing: key.easing.into(),
                })
                .collect(),
            keys_truncated: channel.keyframes.len() > MAX_POSITION_KEYS,
        }
    }
}

pub(in crate::automation) fn valid_position_key_edit(edit: &Edit) -> bool {
    match edit {
        Edit::UpsertClipPositionKey {
            clip,
            time,
            x_millipixels,
            y_millipixels,
        } => {
            clip.0 > 0
                && time.0 >= 0
                && [x_millipixels.0, y_millipixels.0].into_iter().all(|value| {
                    (-MAX_CLIP_POSITION_MILLIPIXELS..=MAX_CLIP_POSITION_MILLIPIXELS)
                        .contains(&value)
                })
        }
        Edit::RemoveClipPositionKey { clip, time }
        | Edit::SetClipPositionKeyEasing { clip, time, .. } => clip.0 > 0 && time.0 >= 0,
        _ => true,
    }
}
