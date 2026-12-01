//! Ordinary append only; the existing scoped batch owns guards and history.
use ct_model::{Timeline, TrackId};

pub(super) fn append(timeline: &mut Timeline) -> TrackId {
    // Use the normal allocator, including loaded IDs and pending reservations.
    // No selected track, copied row or implicit source placement is involved.
    timeline.add_track(timeline.tracks.len())
}

#[cfg(test)]
#[path = "add_track/tests.rs"]
mod tests;
