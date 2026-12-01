//! The existing static pitch scalar only; no gain-envelope or keep-pitch edits.
use super::super::protocol::{MAX_CLIP_PITCH_MILLISEMITONES, MIN_CLIP_PITCH_MILLISEMITONES};
use ct_model::{ClipId, EditError, Timeline};

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    millisemitones: i64,
) -> ct_model::EditResult<()> {
    if !(MIN_CLIP_PITCH_MILLISEMITONES..=MAX_CLIP_PITCH_MILLISEMITONES).contains(&millisemitones) {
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
            "clip pitch requires an audio clip".into(),
        ));
    }
    let value = millisemitones as f32 / 1000.0;
    // Pitch is not animated. Volume keys/other audio settings are independent;
    // preserve original bits on equality, allow only explicit scalar repair.
    if clip.audio.pitch != value {
        clip.audio.pitch = value;
    }
    Ok(())
}
