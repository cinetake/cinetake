//! The existing background palette field only; no defaults or parameter edits.
use ct_model::{ClipId, ClipSource, EditError, Timeline};
fn locate(timeline: &Timeline, id: ClipId) -> ct_model::EditResult<(usize, usize)> {
    if id.0 == 0 {
        return Err(EditError::InvalidTime);
    }
    let mut found = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let at = found.next().ok_or(EditError::NotFound)?;
    if found.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "background clip identity is ambiguous".into(),
        ));
    }
    if timeline.tracks[at.0].locked {
        return Err(EditError::Locked);
    }
    Ok(at)
}
pub(super) fn colors(timeline: &Timeline, id: ClipId) -> ct_model::EditResult<[[u8; 4]; 3]> {
    let (track, index) = locate(timeline, id)?;
    match &timeline.tracks[track].clips[index].source {
        ClipSource::Background(background) => Ok(background.colors),
        _ => Err(EditError::UnsupportedGroup(
            "palette editing requires an existing procedural background".into(),
        )),
    }
}
pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    colors: [[u8; 4]; 3],
) -> ct_model::EditResult<()> {
    let (track, index) = locate(timeline, id)?;
    let ClipSource::Background(background) = &mut timeline.tracks[track].clips[index].source else {
        return Err(EditError::UnsupportedGroup(
            "palette editing requires an existing procedural background".into(),
        ));
    };
    if background.colors != colors {
        background.colors = colors;
    }
    Ok(())
}
#[cfg(test)]
#[path = "background_palette/tests.rs"]
mod tests;
