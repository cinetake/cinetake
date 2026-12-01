//! The existing noise-removal slot only; no new analysis, DSP or acquisition.
use ct_model::{Clip, ClipId, EditError, Timeline, audio::NoiseRemoval};

use super::super::protocol::valid_clip_noise_removal;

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
    if !clip.source.has_audio() {
        return Err(EditError::UnsupportedGroup(
            "clip noise removal requires an audio clip".into(),
        ));
    }
    Ok(clip)
}

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    amount_ppm: u64,
) -> ct_model::EditResult<()> {
    if !valid_clip_noise_removal(amount_ppm) {
        return Err(EditError::InvalidTime);
    }
    let clip = target(timeline, id)?;
    let noise = NoiseRemoval {
        amount: amount_ppm as f32 / 1_000_000.0,
    };
    // Some0 is an explicit effect, not None. Equality keeps old negative-zero bits.
    if clip.audio.effects.noise_removal != Some(noise) {
        clip.audio.effects.noise_removal = Some(noise);
    }
    Ok(())
}

pub(super) fn clear(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    // Recovery removal does not validate the old amount or unrelated effects.
    let _ = target(timeline, id)?.audio.effects.noise_removal.take();
    Ok(())
}

#[cfg(test)]
#[path = "clip_noise_removal/tests.rs"]
mod tests;
