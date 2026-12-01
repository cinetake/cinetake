//! The existing compressor slot only; all other audio properties remain authored.
use ct_model::{Clip, ClipId, EditError, Timeline, audio::Compressor};

use super::super::protocol::valid_clip_compressor;

#[derive(Clone, Copy)]
pub(super) struct Parameters {
    pub(super) threshold_millidb: i64,
    pub(super) ratio_milli: u64,
    pub(super) attack_micros: u64,
    pub(super) release_ms: u64,
    pub(super) makeup_millidb: u64,
    pub(super) knee_millidb: u64,
}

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
            "clip compressor requires an audio clip".into(),
        ));
    }
    Ok(clip)
}

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    value: Parameters,
) -> ct_model::EditResult<()> {
    // The shared predicate checks all six UI unit bounds before float conversion.
    if !valid_clip_compressor(
        value.threshold_millidb,
        value.ratio_milli,
        value.attack_micros,
        value.release_ms,
        value.makeup_millidb,
        value.knee_millidb,
    ) {
        return Err(EditError::InvalidTime);
    }
    let clip = target(timeline, id)?;
    let compressor = Compressor {
        threshold_db: value.threshold_millidb as f32 / 1000.0,
        ratio: value.ratio_milli as f32 / 1000.0,
        attack_ms: value.attack_micros as f32 / 1000.0,
        release_ms: value.release_ms as f32,
        makeup_db: value.makeup_millidb as f32 / 1000.0,
        knee_db: value.knee_millidb as f32 / 1000.0,
    };
    // Equality deliberately preserves existing -0 bits instead of normalizing.
    if clip.audio.effects.compressor != Some(compressor) {
        clip.audio.effects.compressor = Some(compressor);
    }
    Ok(())
}

pub(super) fn clear(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    // Recovery removal does not depend on validation of the old numeric slot.
    let _ = target(timeline, id)?.audio.effects.compressor.take();
    Ok(())
}

#[cfg(test)]
#[path = "clip_compressor/tests.rs"]
mod tests;
