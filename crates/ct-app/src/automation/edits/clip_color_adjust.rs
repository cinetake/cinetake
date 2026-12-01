//! Existing built-in color slot only; custom effects and authored channels stay.
use super::super::protocol::valid_clip_color_adjust;
use ct_model::{Clip, ClipId, EditError, Timeline, effects::ColorAdjust};

#[derive(Clone, Copy)]
pub(super) struct Parameters {
    pub(super) brightness_milli: i64,
    pub(super) contrast_milli: i64,
    pub(super) saturation_milli: i64,
    pub(super) temperature_milli: i64,
    pub(super) gamma_milli: u64,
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
            "built-in color adjustment requires a picture with a visual-effect style path".into(),
        ));
    }
    Ok(clip)
}

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    value: Parameters,
) -> ct_model::EditResult<()> {
    if !valid_clip_color_adjust(
        value.brightness_milli,
        value.contrast_milli,
        value.saturation_milli,
        value.temperature_milli,
        value.gamma_milli,
    ) {
        return Err(EditError::InvalidTime);
    }
    let clip = target(timeline, id)?;
    let adjust = ColorAdjust {
        brightness: value.brightness_milli as f32 / 1000.0,
        contrast: value.contrast_milli as f32 / 1000.0,
        saturation: value.saturation_milli as f32 / 1000.0,
        temperature: value.temperature_milli as f32 / 1000.0,
        gamma: value.gamma_milli as f32 / 1000.0,
    };
    // Present neutral and absent differ. Equal admitted fields preserve -0 bits.
    if clip.effects.color != Some(adjust) {
        clip.effects.color = Some(adjust);
    }
    Ok(())
}

pub(super) fn clear(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    // Explicit recovery may remove an invalid old slot, without validating it.
    let _ = target(timeline, id)?.effects.color.take();
    Ok(())
}

#[cfg(test)]
#[path = "clip_color_adjust/tests.rs"]
mod tests;
