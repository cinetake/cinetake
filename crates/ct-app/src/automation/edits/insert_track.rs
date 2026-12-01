//! Existing relative UI insertion, resolving one current local saved anchor.
use super::super::protocol::TrackSide;
use ct_model::{EditError, Timeline, TrackId};

pub(super) fn insert(
    timeline: &mut Timeline,
    anchor: TrackId,
    side: TrackSide,
) -> ct_model::EditResult<TrackId> {
    let mut matching = timeline
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, track)| track.id == anchor);
    let index = matching.next().ok_or(EditError::NotFound)?.0;
    if matching.next().is_some() {
        return Err(EditError::InvalidTime);
    }
    // A locked anchor remains unchanged: the actual UI permits inserting beside
    // it. Scope/ancestor locks are still checked by the ordinary scoped batch.
    let at = match side {
        TrackSide::Above => index.checked_add(1).ok_or(EditError::InvalidTime)?,
        TrackSide::Below => index,
    };
    Ok(timeline.add_track(at))
}

#[cfg(test)]
#[path = "insert_track/tests.rs"]
mod tests;
