//! Independent raw shadow/glow metadata; no source or rendering admission.
use super::{ClipGlow, ClipPoseValue, ClipShadow, ClipShadowGlow};
use ct_model::Clip;

pub(super) fn inspect(clip: &Clip) -> ClipShadowGlow {
    let shadow = clip
        .effects
        .shadow
        .as_ref()
        .map_or(ClipShadow::None {}, |saved| {
            match (
                ClipPoseValue::from_saved(saved.offset[0]),
                ClipPoseValue::from_saved(saved.offset[1]),
                ClipPoseValue::from_saved(saved.blur),
            ) {
                (Some(offset_x), Some(offset_y), Some(blur)) => ClipShadow::Finite {
                    color: saved.color,
                    offset_x,
                    offset_y,
                    blur,
                },
                _ => ClipShadow::Invalid {},
            }
        });
    let glow = clip
        .effects
        .glow
        .as_ref()
        .map_or(ClipGlow::None {}, |saved| {
            match (
                ClipPoseValue::from_saved(saved.radius),
                ClipPoseValue::from_saved(saved.intensity),
            ) {
                (Some(radius), Some(intensity)) => ClipGlow::Finite {
                    color: saved.color,
                    radius,
                    intensity,
                },
                _ => ClipGlow::Invalid {},
            }
        });
    ClipShadowGlow { shadow, glow }
}

#[cfg(test)]
#[path = "clip_shadow_glow/tests.rs"]
mod tests;
