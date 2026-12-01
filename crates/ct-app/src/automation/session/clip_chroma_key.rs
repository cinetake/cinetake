//! O(1) raw saved chroma metadata; no style/source/parameter validation or I/O.
use super::{ClipChromaKey, ClipPoseValue};
use ct_model::Clip;

pub(super) fn inspect(clip: &Clip) -> ClipChromaKey {
    let Some(saved) = clip.effects.chroma_key.as_ref() else {
        return ClipChromaKey::None {};
    };
    match (
        ClipPoseValue::from_saved(saved.tolerance),
        ClipPoseValue::from_saved(saved.softness),
        ClipPoseValue::from_saved(saved.despill),
    ) {
        (Some(tolerance), Some(softness), Some(despill)) => ClipChromaKey::Finite {
            color: saved.color,
            tolerance,
            softness,
            despill,
        },
        _ => ClipChromaKey::Invalid {},
    }
}

#[cfg(test)]
#[path = "clip_chroma_key/tests.rs"]
mod tests;
