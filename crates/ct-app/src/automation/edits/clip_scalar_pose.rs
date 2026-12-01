//! Only the saved constant scalar of one eligible, unique focused picture clip.
use ct_model::{Clip, ClipId, EditError, Timeline};

use super::super::protocol::{
    MAX_CLIP_ROTATION_MILLIDEGREES, MAX_CLIP_SCALE_PPM, MIN_CLIP_SCALE_PPM,
};

fn picture(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<&mut Clip> {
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
    if !clip.source.has_video() {
        return Err(EditError::UnsupportedGroup(
            "constant picture scale/rotation requires a picture clip".into(),
        ));
    }
    Ok(clip)
}

pub(super) fn set_scale(timeline: &mut Timeline, id: ClipId, ppm: u64) -> ct_model::EditResult<()> {
    if !(MIN_CLIP_SCALE_PPM..=MAX_CLIP_SCALE_PPM).contains(&ppm) {
        return Err(EditError::InvalidTime);
    }
    let clip = picture(timeline, id)?;
    if clip.transform.scale.is_animated() {
        return Err(EditError::UnsupportedGroup(
            "authored scale keys cannot be replaced".into(),
        ));
    }
    // Bounds precede conversion. The saved f32 is the ordinary rounded integer
    // cast divided by 1e6, not an exact rational or a one-to-one PPM encoding.
    let value = ppm as f32 / 1_000_000.0;
    if clip.transform.scale.value != value {
        clip.transform.scale.value = value;
    }
    Ok(())
}

pub(super) fn set_rotation(
    timeline: &mut Timeline,
    id: ClipId,
    millidegrees: i64,
) -> ct_model::EditResult<()> {
    if !(-MAX_CLIP_ROTATION_MILLIDEGREES..=MAX_CLIP_ROTATION_MILLIDEGREES).contains(&millidegrees) {
        return Err(EditError::InvalidTime);
    }
    let clip = picture(timeline, id)?;
    if clip.transform.rotation.is_animated() {
        return Err(EditError::UnsupportedGroup(
            "authored rotation keys cannot be replaced".into(),
        ));
    }
    let value = millidegrees as f32 / 1_000.0;
    // Equality is deliberate: an admitted zero preserves a saved negative zero.
    if clip.transform.rotation.value != value {
        clip.transform.rotation.value = value;
    }
    Ok(())
}

#[cfg(test)]
#[path = "clip_scalar_pose/tests.rs"]
mod tests;
