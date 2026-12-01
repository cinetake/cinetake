//! Only a constant saved picture position, under the existing batch authority.
use ct_model::{ClipId, EditError, Timeline};

use super::super::protocol::MAX_CLIP_POSITION_MILLIPIXELS;

pub(super) fn set(timeline: &mut Timeline, id: ClipId, x: i64, y: i64) -> ct_model::EditResult<()> {
    // Match the Properties +/-100000px range before either float conversion.
    if [x, y].into_iter().any(|value| {
        !(-MAX_CLIP_POSITION_MILLIPIXELS..=MAX_CLIP_POSITION_MILLIPIXELS).contains(&value)
    }) {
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
    if !clip.source.has_video() {
        return Err(EditError::UnsupportedGroup(
            "constant position requires a picture clip".into(),
        ));
    }
    if clip.transform.position.is_animated() {
        return Err(EditError::UnsupportedGroup(
            "authored position keys cannot be replaced".into(),
        ));
    }
    // This is the existing f32 position representation. Millipixels near the
    // range edges can quantize to one value; equality never rewrites either axis.
    let value = [x as f32 / 1000.0, y as f32 / 1000.0];
    if clip.transform.position.value != value {
        clip.transform.position.value = value;
    }
    Ok(())
}

#[cfg(test)]
#[path = "clip_position_write/tests.rs"]
mod tests;
