//! Only the admitted static volume base; no envelope, fades or effect changes.
use super::super::protocol::{CLIP_GAIN_PPM_DENOMINATOR, MAX_CLIP_GAIN_PPM};
use ct_model::{ClipId, EditError, Timeline};

pub(super) fn set(timeline: &mut Timeline, id: ClipId, ppm: u64) -> ct_model::EditResult<()> {
    if ppm > MAX_CLIP_GAIN_PPM {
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
    if !clip.source.has_audio() {
        return Err(EditError::UnsupportedGroup(
            "constant clip gain requires an audio clip".into(),
        ));
    }
    if clip.audio.volume.is_animated() {
        return Err(EditError::UnsupportedGroup(
            "authored volume keys cannot be replaced".into(),
        ));
    }
    let gain = ppm as f32 / CLIP_GAIN_PPM_DENOMINATOR as f32;
    // True f32 equality preserves a saved negative zero. Only an explicit valid
    // replacement may repair bad legacy STATIC gain; no other data is normalized.
    if clip.audio.volume.value != gain {
        clip.audio.volume.value = gain;
    }
    Ok(())
}

#[cfg(test)]
#[path = "clip_gain/tests.rs"]
mod tests;
