//! Existing whole-track gain only; no mute, ducking or clip-envelope writes.
use super::super::protocol::{MAX_TRACK_GAIN_MILLIDB, MIN_TRACK_GAIN_MILLIDB};
use ct_model::{EditError, Timeline, TrackId};

pub(super) fn set(timeline: &mut Timeline, id: TrackId, millidb: i64) -> ct_model::EditResult<()> {
    // Prove the complete signed input domain before its float conversion.
    if !(MIN_TRACK_GAIN_MILLIDB..=MAX_TRACK_GAIN_MILLIDB).contains(&millidb) {
        return Err(EditError::InvalidTime);
    }
    let mut matches = timeline
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| t.id == id);
    let index = matches.next().ok_or(EditError::NotFound)?.0;
    if matches.next().is_some() {
        return Err(EditError::UnsupportedGroup(
            "automation track identity is ambiguous".into(),
        ));
    }
    let track = &mut timeline.tracks[index];
    if track.locked {
        return Err(EditError::Locked);
    }
    let gain = if millidb == MIN_TRACK_GAIN_MILLIDB {
        0.0
    } else {
        ct_model::audio::db_to_gain((millidb as f32) / 1000.0)
    };
    if track.volume != gain {
        track.volume = gain;
    }
    Ok(())
}

#[cfg(test)]
#[path = "track_gain/tests.rs"]
mod tests;
