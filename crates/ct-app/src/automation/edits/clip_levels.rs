//! Existing AudioPreset level targets; no measurement, cache, DSP or source I/O.
use ct_model::{
    Clip, ClipId, EditError, Timeline,
    audio::{Leveling, Normalize},
};

use super::super::protocol::{valid_clip_leveling, valid_clip_normalize};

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
            "clip level targets require an audio clip".into(),
        ));
    }
    Ok(clip)
}

pub(super) fn set_leveling(
    timeline: &mut Timeline,
    id: ClipId,
    target_millilufs: i64,
) -> ct_model::EditResult<()> {
    if !valid_clip_leveling(target_millilufs) {
        return Err(EditError::InvalidTime);
    }
    let effects = &mut target(timeline, id)?.audio.effects;
    let leveling = Leveling {
        target_lufs: target_millilufs as f32 / 1000.0,
    };
    // Match the actual AudioPreset: selecting one level target replaces the other.
    if effects.leveling != Some(leveling) || effects.normalize.is_some() {
        effects.leveling = Some(leveling);
        effects.normalize = None;
    }
    Ok(())
}

pub(super) fn set_normalize(
    timeline: &mut Timeline,
    id: ClipId,
    peak_millidb: i64,
) -> ct_model::EditResult<()> {
    if !valid_clip_normalize(peak_millidb) {
        return Err(EditError::InvalidTime);
    }
    let effects = &mut target(timeline, id)?.audio.effects;
    let normalize = Normalize {
        peak_db: peak_millidb as f32 / 1000.0,
    };
    // A target equal by itself is not a noop when the opposite slot is present.
    if effects.normalize != Some(normalize) || effects.leveling.is_some() {
        effects.normalize = Some(normalize);
        effects.leveling = None;
    }
    Ok(())
}

pub(super) fn clear_leveling(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    // Recovery clears only the named slot without validating either old target.
    let _ = target(timeline, id)?.audio.effects.leveling.take();
    Ok(())
}

pub(super) fn clear_normalize(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    let _ = target(timeline, id)?.audio.effects.normalize.take();
    Ok(())
}

#[cfg(test)]
#[path = "clip_levels/tests.rs"]
mod tests;
