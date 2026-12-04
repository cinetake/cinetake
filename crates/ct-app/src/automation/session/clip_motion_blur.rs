//! Raw owning-composition exposure and camera flag; no sample/source validation.
use super::{ClipMotionBlur, I64};
use ct_model::Clip;

pub(super) fn inspect(clip: &Clip) -> ClipMotionBlur {
    clip.effects
        .motion_blur
        .as_ref()
        .map_or(ClipMotionBlur::None {}, |saved| ClipMotionBlur::Saved {
            exposure: I64(saved.exposure.ticks()),
            include_camera: saved.include_camera,
            include_content: saved.include_content,
        })
}

#[cfg(test)]
#[path = "clip_motion_blur/tests.rs"]
mod tests;
