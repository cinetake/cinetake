//! Exact saved identities around the ordinary vector-only track move.
use ct_model::{EditError, Timeline, TrackId};
use std::collections::HashSet;

use super::super::protocol::TrackSide;

const MAX_TRAVERSED_TRACKS: usize = 64;

pub(super) fn move_relative(
    timeline: &mut Timeline,
    track: TrackId,
    anchor: TrackId,
    side: TrackSide,
) -> ct_model::EditResult<()> {
    if track == anchor {
        return Err(EditError::InvalidTime);
    }
    // Reordering cannot resolve an ambiguous saved identity, including an
    // unrelated duplicate that would make track-based sidechains ambiguous.
    let mut seen = HashSet::with_capacity(timeline.tracks.len());
    let (mut from, mut anchor_index) = (None, None);
    for (index, row) in timeline.tracks.iter().enumerate() {
        if !seen.insert(row.id) {
            return Err(EditError::InvalidTime);
        }
        if row.id == track {
            from = Some(index);
        }
        if row.id == anchor {
            anchor_index = Some(index);
        }
    }
    let from = from.ok_or(EditError::NotFound)?;
    let anchor_index = anchor_index.ok_or(EditError::NotFound)?;
    let low = from.min(anchor_index);
    let high = from.max(anchor_index);
    if high - low >= MAX_TRAVERSED_TRACKS {
        return Err(EditError::InvalidTime);
    }
    if timeline.tracks[low..=high].iter().any(|row| row.locked) {
        return Err(EditError::Locked);
    }
    // Index0 is bottom. Resolve the anchor in the vector AFTER source removal:
    // Above inserts one index higher; Below inserts at the anchor's index.
    let anchor_after = anchor_index - usize::from(from < anchor_index);
    let to = match side {
        TrackSide::Above => anchor_after.checked_add(1).ok_or(EditError::InvalidTime)?,
        TrackSide::Below => anchor_after,
    };
    if from == to {
        return Ok(());
    }
    // All admission precedes the only mutation. The existing model moves the
    // whole Track without clock evaluation, source remapping or normalization.
    timeline.move_track(from, to)
}

#[cfg(test)]
#[path = "move_track/tests.rs"]
mod tests;
