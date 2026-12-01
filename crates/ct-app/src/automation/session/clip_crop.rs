//! O(1) stored-channel observation, independent of sources and edit eligibility.
use super::{ClipCrop, ClipPoseValue};
use ct_model::Clip;

pub(super) fn inspect(clip: &Clip) -> ClipCrop {
    let crop = &clip.transform.crop;
    if !crop.keyframes.is_empty() {
        return ClipCrop::Custom {};
    }
    match crop.value.map(ClipPoseValue::from_saved) {
        [Some(left), Some(top), Some(right), Some(bottom)] => ClipCrop::Constant {
            value: [left, top, right, bottom],
        },
        _ => ClipCrop::Invalid {},
    }
}

#[cfg(test)]
#[path = "clip_crop/tests.rs"]
mod tests;
