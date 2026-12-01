//! Existing whole mask slot, without edits to any other effect or clip data.
use super::super::protocol::{ClipMaskShape, valid_clip_mask};
use ct_model::{
    Clip, ClipId, EditError, Timeline,
    effects::{Mask, MaskShape},
};

#[derive(Clone, Copy)]
pub(super) struct Parameters {
    pub(super) shape: ClipMaskShape,
    pub(super) left_ppm: i64,
    pub(super) top_ppm: i64,
    pub(super) width_ppm: u64,
    pub(super) height_ppm: u64,
    pub(super) radius_millipixels: u64,
    pub(super) feather_millipixels: u64,
    pub(super) invert: bool,
}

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
            "mask requires a supported visual-effect style path".into(),
        ));
    }
    Ok(clip)
}

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    value: Parameters,
) -> ct_model::EditResult<()> {
    if !valid_clip_mask(
        value.left_ppm,
        value.top_ppm,
        value.width_ppm,
        value.height_ppm,
        value.radius_millipixels,
        value.feather_millipixels,
    ) {
        return Err(EditError::InvalidTime);
    }
    let clip = target(timeline, id)?;
    let mask = Mask {
        shape: match value.shape {
            ClipMaskShape::Rectangle => MaskShape::Rectangle,
            ClipMaskShape::Ellipse => MaskShape::Ellipse,
        },
        rect: [
            value.left_ppm as f32 / 1_000_000.0,
            value.top_ppm as f32 / 1_000_000.0,
            value.width_ppm as f32 / 1_000_000.0,
            value.height_ppm as f32 / 1_000_000.0,
        ],
        radius: value.radius_millipixels as f32 / 1000.0,
        feather: value.feather_millipixels as f32 / 1000.0,
        invert: value.invert,
    };
    // Radius remains authored metadata for Ellipse; equal values keep -0 bits.
    if clip.effects.mask != Some(mask) {
        clip.effects.mask = Some(mask);
    }
    Ok(())
}
pub(super) fn clear(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    let _ = target(timeline, id)?.effects.mask.take();
    Ok(())
}

#[cfg(test)]
#[path = "clip_mask/tests.rs"]
mod tests;
