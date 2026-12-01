//! Explicit whole-curve caption fade replacement, using the existing duration API.
use super::super::protocol::I64;
use super::*;
use ct_model::captions::{CaptionFade, CaptionId, CaptionTrack};

pub(super) fn set(
    lane: &mut CaptionTrack,
    id: CaptionId,
    entry: I64,
    exit: I64,
) -> ct_model::EditResult<()> {
    if entry.0 < 0 || exit.0 < 0 {
        return Err(EditError::InvalidTime);
    }
    let cue = lane.cue_mut(id).ok_or(EditError::NotFound)?;
    let duration = i128::from(cue.end.ticks()) - i128::from(cue.start.ticks());
    if cue.start < Time::ZERO
        || duration <= 0
        || i128::from(entry.0) + i128::from(exit.0) > duration
    {
        return Err(EditError::InvalidTime);
    }
    let duration = i64::try_from(duration)
        .map(Time)
        .map_err(|_| EditError::InvalidTime)?;
    let fade = CaptionFade::with_durations(duration, Time(entry.0), Time(exit.0))
        .ok_or(EditError::InvalidTime)?;
    if cue.fade.as_ref() != Some(&fade) {
        // Explicit Set replaces any authored/trim-preserved curve in full.
        // The existing root validation still checks absolute visual key times.
        cue.fade = Some(fade);
    }
    Ok(())
}

pub(super) fn clear(lane: &mut CaptionTrack, id: CaptionId) -> ct_model::EditResult<()> {
    let cue = lane.cue_mut(id).ok_or(EditError::NotFound)?;
    if cue.fade.is_some() {
        cue.fade = None;
    }
    Ok(())
}
