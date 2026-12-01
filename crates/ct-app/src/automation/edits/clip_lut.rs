//! Strength/removal of an existing LUT slot only; never resolve its saved path.
use super::super::protocol::valid_clip_lut_strength;
use ct_model::{Clip, ClipId, EditError, Timeline};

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
            "LUT strength/removal requires a supported visual-effect style path".into(),
        ));
    }
    Ok(clip)
}

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    strength_ppm: u64,
) -> ct_model::EditResult<()> {
    if !valid_clip_lut_strength(strength_ppm) {
        return Err(EditError::InvalidTime);
    }
    let saved = target(timeline, id)?.effects.lut.as_mut().ok_or_else(|| {
        EditError::UnsupportedGroup("LUT strength requires an existing LUT slot".into())
    })?;
    let strength = strength_ppm as f32 / 1_000_000.0;
    // Equal values keep their original bits (including -0); path metadata is untouched.
    if saved.strength != strength {
        saved.strength = strength;
    }
    Ok(())
}
pub(super) fn clear(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    // Recovery need not validate or resolve the removed value/path.
    let _ = target(timeline, id)?.effects.lut.take();
    Ok(())
}

#[cfg(test)]
#[path = "clip_lut/tests.rs"]
mod tests;
