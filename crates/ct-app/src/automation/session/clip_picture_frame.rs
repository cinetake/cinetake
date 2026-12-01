//! Independent static saved slots only; no source validation or rendering.
use super::{ClipBorder, ClipCorners, ClipPictureFrame, ClipPoseValue};
use ct_model::Clip;

pub(super) fn inspect(clip: &Clip) -> ClipPictureFrame {
    let corners = clip
        .effects
        .corners
        .as_ref()
        .map_or(ClipCorners::None {}, |saved| {
            ClipPoseValue::from_saved(saved.radius).map_or(ClipCorners::Invalid {}, |radius| {
                ClipCorners::Finite { radius }
            })
        });
    let border = clip
        .effects
        .border
        .as_ref()
        .map_or(ClipBorder::None {}, |saved| {
            ClipPoseValue::from_saved(saved.width).map_or(ClipBorder::Invalid {}, |width| {
                ClipBorder::Finite {
                    color: saved.color,
                    width,
                }
            })
        });
    ClipPictureFrame { corners, border }
}

#[cfg(test)]
#[path = "clip_picture_frame/tests.rs"]
mod tests;
