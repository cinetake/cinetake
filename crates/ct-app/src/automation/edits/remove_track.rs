//! Empty-track removal only; ordinary model consequences must remain absent.
use ct_model::{EditError, Timeline, TrackId};

pub(super) fn remove(timeline: &mut Timeline, id: TrackId) -> ct_model::EditResult<()> {
    let mut matching = timeline
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, track)| track.id == id);
    let (index, target) = matching.next().ok_or(EditError::NotFound)?;
    if matching.next().is_some() {
        return Err(EditError::InvalidTime);
    }
    if target.locked {
        return Err(EditError::Locked);
    }
    if !target.clips.is_empty() {
        return Err(EditError::InvalidTime);
    }
    timeline.validate().map_err(|_| EditError::InvalidTime)?;
    let mut expected = timeline.clone();
    expected.tracks.remove(index);
    let mut candidate = timeline.clone();
    candidate.remove_track(index)?;
    candidate.validate().map_err(|_| EditError::InvalidTime)?;
    // The ordinary command can remap local audio sources or settle unrelated
    // sync groups. This deliberately narrower API refuses every such side effect.
    if candidate != expected {
        return Err(EditError::InvalidTime);
    }
    *timeline = candidate;
    Ok(())
}

#[cfg(test)]
#[path = "remove_track/tests.rs"]
mod tests;
