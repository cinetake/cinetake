//! The existing independent Fade In/Out controls, as an atomic saved-field pair.
use ct_model::{ClipId, EditError, Time, Timeline};

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    fade_in: Time,
    fade_out: Time,
) -> ct_model::EditResult<()> {
    if fade_in < Time::ZERO || fade_out < Time::ZERO {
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
            "audio fades require a clip with audio".into(),
        ));
    }
    if clip.duration <= Time::ZERO || fade_in > clip.duration || fade_out > clip.duration {
        return Err(EditError::InvalidTime);
    }
    // Opposing fades may overlap, just as in Properties. The existing DSP fits
    // their lengths proportionally; do not add them here or bake fitted values.
    if clip.audio.fade_in != fade_in || clip.audio.fade_out != fade_out {
        clip.audio.fade_in = fade_in;
        clip.audio.fade_out = fade_out;
    }
    Ok(())
}

#[cfg(test)]
#[path = "clip_fades/tests.rs"]
mod tests;
