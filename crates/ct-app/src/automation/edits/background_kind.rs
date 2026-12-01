//! Existing background ComboBox semantics: change only the saved kind.
use super::super::protocol::BackgroundCreateKind;
use ct_model::{BackgroundKind, ClipId, ClipSource, EditError, Timeline};
fn locate(timeline: &Timeline, id: ClipId) -> ct_model::EditResult<(usize, usize)> {
    if id.0 == 0 {
        return Err(EditError::InvalidTime);
    }
    let mut matching = timeline.tracks.iter().enumerate().flat_map(|(track, row)| {
        row.clips
            .iter()
            .enumerate()
            .filter_map(move |(index, clip)| (clip.id == id).then_some((track, index)))
    });
    let at = matching.next().ok_or(EditError::NotFound)?;
    if matching.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "background clip identity is ambiguous".into(),
        ));
    }
    if timeline.tracks[at.0].locked {
        return Err(EditError::Locked);
    }
    Ok(at)
}
pub(super) fn kind(timeline: &Timeline, id: ClipId) -> ct_model::EditResult<BackgroundKind> {
    let (track, index) = locate(timeline, id)?;
    match &timeline.tracks[track].clips[index].source {
        ClipSource::Background(background) => Ok(background.kind),
        _ => Err(EditError::UnsupportedGroup(
            "kind editing requires an existing procedural background".into(),
        )),
    }
}
pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    kind: BackgroundCreateKind,
) -> ct_model::EditResult<()> {
    let (track, index) = locate(timeline, id)?;
    let ClipSource::Background(background) = &mut timeline.tracks[track].clips[index].source else {
        return Err(EditError::UnsupportedGroup(
            "kind editing requires an existing procedural background".into(),
        ));
    };
    let kind = kind.into();
    if background.kind != kind {
        background.kind = kind;
    }
    Ok(())
}
#[cfg(test)]
#[path = "background_kind/tests.rs"]
mod tests;
