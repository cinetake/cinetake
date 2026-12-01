//! Literal naming of exactly one saved track in the current scoped timeline.
use super::super::protocol::TrackName;
use ct_model::{EditError, Timeline, TrackId};

pub(super) fn rename(
    timeline: &mut Timeline,
    id: TrackId,
    name: &TrackName,
) -> ct_model::EditResult<()> {
    let mut matches = timeline
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.id == id);
    let (index, track) = matches.next().ok_or(EditError::NotFound)?;
    if matches.next().is_some() {
        return Err(EditError::InvalidTime);
    }
    if track.locked {
        return Err(EditError::Locked);
    }
    let value = match name {
        TrackName::None => None,
        TrackName::Name(value) => Some(value.clone()),
    };
    if track.name != value {
        timeline.tracks[index].name = value;
    }
    Ok(())
}

#[cfg(test)]
#[path = "track_names/tests.rs"]
mod tests;
