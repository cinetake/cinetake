//! Raw saved mask metadata only; source/domain/render admission is separate.
use super::{ClipMask, ClipMaskShape, ClipPoseValue};
use ct_model::{Clip, effects::MaskShape};

pub(super) fn inspect(clip: &Clip) -> ClipMask {
    let Some(saved) = clip.effects.mask.as_ref() else {
        return ClipMask::None {};
    };
    match (
        ClipPoseValue::from_saved(saved.rect[0]),
        ClipPoseValue::from_saved(saved.rect[1]),
        ClipPoseValue::from_saved(saved.rect[2]),
        ClipPoseValue::from_saved(saved.rect[3]),
        ClipPoseValue::from_saved(saved.radius),
        ClipPoseValue::from_saved(saved.feather),
    ) {
        (Some(left), Some(top), Some(width), Some(height), Some(radius), Some(feather)) => {
            ClipMask::Finite {
                shape: match saved.shape {
                    MaskShape::Rectangle => ClipMaskShape::Rectangle,
                    MaskShape::Ellipse => ClipMaskShape::Ellipse,
                },
                left,
                top,
                width,
                height,
                radius,
                feather,
                invert: saved.invert,
            }
        }
        _ => ClipMask::Invalid {},
    }
}

#[cfg(test)]
#[path = "clip_mask/tests.rs"]
mod tests;
