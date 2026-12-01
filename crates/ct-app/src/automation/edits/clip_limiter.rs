//! The existing limiter slot only; no other effect, envelope or DSP changes.
use ct_model::{Clip, ClipId, EditError, Timeline, audio::Limiter};

use super::super::protocol::valid_clip_limiter;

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
            "clip limiter requires an audio clip".into(),
        ));
    }
    Ok(clip)
}

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    ceiling_millidb: i64,
    release_ms: u64,
) -> ct_model::EditResult<()> {
    // Match the current audio-effects UI before either integer is converted.
    if !valid_clip_limiter(ceiling_millidb, release_ms) {
        return Err(EditError::InvalidTime);
    }
    let clip = target(timeline, id)?;
    let limiter = Limiter {
        ceiling_db: ceiling_millidb as f32 / 1000.0,
        release_ms: release_ms as f32,
    };
    // Preserve saved bits on true equality, including an existing negative zero.
    if clip.audio.effects.limiter != Some(limiter) {
        clip.audio.effects.limiter = Some(limiter);
    }
    Ok(())
}

pub(super) fn clear(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    // Recovery removal does not validate the old slot or its numeric values.
    let _ = target(timeline, id)?.audio.effects.limiter.take();
    Ok(())
}

#[cfg(test)]
#[path = "clip_limiter/tests.rs"]
mod tests;
