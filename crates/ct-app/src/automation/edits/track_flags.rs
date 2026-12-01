//! Named track flags only; the caller owns the existing atomic scoped edit.
use super::super::protocol::U64;
use ct_model::{EditError, Timeline, Track};

fn target(timeline: &mut Timeline, id: U64) -> ct_model::EditResult<&mut Track> {
    // Track IDs are saved identities, not row indices. Never choose the first
    // match from malformed duplicate identities or search a child composition.
    let mut matching = timeline
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, track)| track.id.0 == id.0);
    let index = matching.next().ok_or(EditError::NotFound)?.0;
    if matching.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "automation track identity is ambiguous".into(),
        ));
    }
    let track = &mut timeline.tracks[index];
    // An equal requested value cannot authorize access to a locked track.
    if track.locked {
        return Err(EditError::Locked);
    }
    Ok(track)
}

pub(super) fn set_muted(timeline: &mut Timeline, id: U64, muted: bool) -> ct_model::EditResult<()> {
    target(timeline, id)?.muted = muted;
    Ok(())
}

pub(super) fn set_hidden(
    timeline: &mut Timeline,
    id: U64,
    hidden: bool,
) -> ct_model::EditResult<()> {
    target(timeline, id)?.hidden = hidden;
    Ok(())
}

#[cfg(test)]
#[path = "track_flags/tests.rs"]
mod tests;
