//! Existing ChromaKey slot only; other style effects and authored state stay.
use super::super::protocol::valid_clip_chroma_key;
use ct_model::{Clip, ClipId, EditError, Timeline, effects::ChromaKey};

#[derive(Clone, Copy)]
pub(super) struct Parameters {
    pub(super) color: [u8; 3],
    pub(super) tolerance_ppm: u64,
    pub(super) softness_ppm: u64,
    pub(super) despill_ppm: u64,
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
    if !ct_engine::layer_style::has_visual_effects(&clip.source) {
        return Err(EditError::UnsupportedGroup(
            "chroma key requires a supported styled picture source".into(),
        ));
    }
    Ok(clip)
}

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    value: Parameters,
) -> ct_model::EditResult<()> {
    if !valid_clip_chroma_key(value.tolerance_ppm, value.softness_ppm, value.despill_ppm) {
        return Err(EditError::InvalidTime);
    }
    let clip = target(timeline, id)?;
    let chroma = ChromaKey {
        color: value.color,
        tolerance: value.tolerance_ppm as f32 / 1_000_000.0,
        softness: value.softness_ppm as f32 / 1_000_000.0,
        despill: value.despill_ppm as f32 / 1_000_000.0,
    };
    // Present default differs from absent; equal fields preserve saved -0 bits.
    if clip.effects.chroma_key != Some(chroma) {
        clip.effects.chroma_key = Some(chroma);
    }
    Ok(())
}

pub(super) fn clear(timeline: &mut Timeline, id: ClipId) -> ct_model::EditResult<()> {
    // Explicit recovery does not validate the old slot's numeric payload.
    let _ = target(timeline, id)?.effects.chroma_key.take();
    Ok(())
}

#[cfg(test)]
#[path = "clip_chroma_key/tests.rs"]
mod tests;
