//! Existing independent corners/border slots, not any other style or source.
use super::super::protocol::{valid_clip_border_width, valid_clip_corner_radius};
use ct_model::{
    Clip, ClipId, EditError, Timeline,
    effects::{Border, RoundedCorners},
};

fn target(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<&mut Clip> {
    let mut matching = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let (track, index) = matching.next().ok_or(EditError::NotFound)?;
    if matching.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "automation clip identity is ambiguous".into(),
        ));
    }
    let track = &mut timeline.tracks[track];
    if track.locked {
        return Err(EditError::Locked);
    }
    let clip = &mut track.clips[index];
    if !ct_engine::layer_style::has_visual_effects(&clip.source) {
        return Err(EditError::UnsupportedGroup(
            "picture frame requires a supported visual-effect style path".into(),
        ));
    }
    Ok(clip)
}

pub(super) fn set_corners(
    timeline: &mut Timeline,
    id: ClipId,
    radius_millipixels: u64,
) -> ct_model::EditResult<()> {
    if !valid_clip_corner_radius(radius_millipixels) {
        return Err(EditError::InvalidTime);
    }
    let clip = target(timeline, id)?;
    let corners = RoundedCorners {
        radius: radius_millipixels as f32 / 1000.0,
    };
    if clip.effects.corners != Some(corners) {
        clip.effects.corners = Some(corners);
    }
    Ok(())
}
pub(super) fn clear_corners(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    let _ = target(timeline, id)?.effects.corners.take();
    Ok(())
}
pub(super) fn set_border(
    timeline: &mut Timeline,
    id: ClipId,
    color: [u8; 4],
    width_millipixels: u64,
) -> ct_model::EditResult<()> {
    if !valid_clip_border_width(width_millipixels) {
        return Err(EditError::InvalidTime);
    }
    let clip = target(timeline, id)?;
    let border = Border {
        color,
        width: width_millipixels as f32 / 1000.0,
    };
    if clip.effects.border != Some(border) {
        clip.effects.border = Some(border);
    }
    Ok(())
}
pub(super) fn clear_border(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    let _ = target(timeline, id)?.effects.border.take();
    Ok(())
}

#[cfg(test)]
#[path = "clip_picture_frame/tests.rs"]
mod tests;
