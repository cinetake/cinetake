//! The existing saved Track camera-follow exemption; caller owns the transaction.
use ct_model::{EditError, Timeline, TrackId};

pub(super) fn set(timeline: &mut Timeline, id: TrackId, exempt: bool) -> ct_model::EditResult<()> {
    // Use only unique saved identities in this focused timeline. Never choose an
    // arbitrary row from malformed duplicate IDs or search nested compositions.
    let mut matching = timeline
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, track)| track.id == id);
    let index = matching.next().ok_or(EditError::NotFound)?.0;
    if matching.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "automation track identity is ambiguous".into(),
        ));
    }
    let track = &mut timeline.tracks[index];
    // Equality never bypasses the ordinary target lock.
    if track.locked {
        return Err(EditError::Locked);
    }
    if track.camera_exempt != exempt {
        track.camera_exempt = exempt;
    }
    Ok(())
}

#[cfg(test)]
#[path = "track_camera/tests.rs"]
mod tests;
