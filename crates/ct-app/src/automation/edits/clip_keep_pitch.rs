//! The saved checkbox only, with the existing non-normal-speed audio admission.
use ct_model::{ClipId, EditError, Timeline};

pub(super) fn set(timeline: &mut Timeline, id: ClipId, enabled: bool) -> ct_model::EditResult<()> {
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
    if !clip.source.has_audio() || clip.speed.is_normal() {
        return Err(EditError::UnsupportedGroup(
            "keep pitch requires a non-normal-speed audio clip".into(),
        ));
    }
    if clip.audio.keep_pitch != enabled {
        clip.audio.keep_pitch = enabled;
    }
    Ok(())
}

#[cfg(test)]
#[path = "clip_keep_pitch/tests.rs"]
mod tests;
