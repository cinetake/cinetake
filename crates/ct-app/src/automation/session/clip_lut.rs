//! O(1) saved strength observation; the saved path is never accessed or disclosed.
use super::{ClipLut, ClipPoseValue};
use ct_model::Clip;

pub(super) fn inspect(clip: &Clip) -> ClipLut {
    let Some(saved) = clip.effects.lut.as_ref() else {
        return ClipLut::None {};
    };
    ClipPoseValue::from_saved(saved.strength)
        .map_or(ClipLut::Invalid {}, |strength| ClipLut::Finite { strength })
}

#[cfg(test)]
#[path = "clip_lut/tests.rs"]
mod tests;
