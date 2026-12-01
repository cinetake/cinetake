//! Constant opacity via the existing picture eligibility, no curve replacement.
use ct_model::{ClipId, EditError, Timeline};

use super::super::protocol::MAX_CLIP_OPACITY_PPM;

pub(super) fn set(timeline: &mut Timeline, id: ClipId, ppm: u64) -> ct_model::EditResult<()> {
    if ppm > MAX_CLIP_OPACITY_PPM {
        return Err(EditError::InvalidTime);
    }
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
    // The Properties opacity row uses this exact saved-source eligibility gate.
    if !clip.source.has_video() {
        return Err(EditError::UnsupportedGroup(
            "constant opacity requires a picture clip".into(),
        ));
    }
    if clip.transform.opacity.is_animated() {
        return Err(EditError::UnsupportedGroup(
            "authored opacity keys cannot be replaced".into(),
        ));
    }
    // Every accepted integer is exactly representable before ordinary f32 division.
    let value = ppm as f32 / MAX_CLIP_OPACITY_PPM as f32;
    if clip.transform.opacity.value != value {
        clip.transform.opacity.value = value;
    }
    Ok(())
}

#[cfg(test)]
#[path = "clip_opacity/tests.rs"]
mod tests;
