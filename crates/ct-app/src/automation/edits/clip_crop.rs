//! Explicit valid replacement of one saved static picture crop, without clamping.
use super::super::protocol::{CLIP_CROP_PPM_DENOMINATOR, valid_clip_crop_ppm};
use ct_model::{ClipId, ClipSource, EditError, Timeline};

pub(super) fn set(timeline: &mut Timeline, id: ClipId, ppm: [u64; 4]) -> ct_model::EditResult<()> {
    if !valid_clip_crop_ppm(ppm) {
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
    if !clip.source.has_video() || matches!(clip.source, ClipSource::Annotation(_)) {
        return Err(EditError::UnsupportedGroup(
            "constant crop requires a non-annotation picture clip".into(),
        ));
    }
    if clip.transform.crop.is_animated() {
        return Err(EditError::UnsupportedGroup(
            "authored crop keys cannot be replaced".into(),
        ));
    }
    let value = ppm.map(|edge| edge as f32 / CLIP_CROP_PPM_DENOMINATOR as f32);
    // Equality deliberately preserves saved signed zero. A real replacement may
    // repair a legacy bad STATIC crop; it changes only this one base array.
    if clip.transform.crop.value != value {
        clip.transform.crop.value = value;
    }
    Ok(())
}

#[cfg(test)]
#[path = "clip_crop/tests.rs"]
mod tests;
