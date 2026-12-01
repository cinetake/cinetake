//! O(1) built-in saved scalars only; no source, effect validation or rendering.
use super::{ClipColorAdjust, ClipPoseValue};
use ct_model::Clip;

pub(super) fn inspect(clip: &Clip) -> ClipColorAdjust {
    let Some(saved) = clip.effects.color.as_ref() else {
        return ClipColorAdjust::None {};
    };
    match (
        ClipPoseValue::from_saved(saved.brightness),
        ClipPoseValue::from_saved(saved.contrast),
        ClipPoseValue::from_saved(saved.saturation),
        ClipPoseValue::from_saved(saved.temperature),
        ClipPoseValue::from_saved(saved.gamma),
    ) {
        (Some(brightness), Some(contrast), Some(saturation), Some(temperature), Some(gamma)) => {
            ClipColorAdjust::Finite {
                brightness,
                contrast,
                saturation,
                temperature,
                gamma,
            }
        }
        _ => ClipColorAdjust::Invalid {},
    }
}

#[cfg(test)]
#[path = "clip_color_adjust/tests.rs"]
mod tests;
