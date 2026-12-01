//! Existing whole-track ducking only; no gain/mute/envelope/source changes.
use super::super::protocol::valid_track_ducking;
use ct_model::{EditError, Timeline, Track, TrackId, audio::Ducking};

fn target(timeline: &mut Timeline, id: TrackId) -> ct_model::EditResult<&mut Track> {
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
    if track.locked {
        return Err(EditError::Locked);
    }
    Ok(track)
}

pub(super) fn set(
    timeline: &mut Timeline,
    id: TrackId,
    depth: u64,
    threshold: i64,
    attack: u64,
    release: u64,
) -> ct_model::EditResult<()> {
    if !valid_track_ducking(depth, threshold, attack, release) {
        return Err(EditError::InvalidTime);
    }
    let track = target(timeline, id)?;
    let ducking = Some(Ducking {
        depth_db: depth as f32 / 1000.0,
        threshold_db: threshold as f32 / 1000.0,
        attack_ms: attack as f32,
        release_ms: release as f32,
    });
    // Float equality deliberately leaves existing negative-zero bits untouched.
    if track.ducking != ducking {
        track.ducking = ducking;
    }
    Ok(())
}

pub(super) fn clear(timeline: &mut Timeline, id: TrackId) -> ct_model::EditResult<()> {
    let track = target(timeline, id)?;
    if track.ducking.is_some() {
        track.ducking = None;
    }
    Ok(())
}

#[cfg(test)]
#[path = "track_ducking/tests.rs"]
mod tests;
