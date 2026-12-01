//! Explicit visual reveal replacement, not word or speech-aligned timing.
use super::super::protocol::I64;
use super::*;
use ct_model::captions::{CaptionId, CaptionTrack, CaptionTypewriter};

pub(super) fn set(
    lane: &mut CaptionTrack,
    id: CaptionId,
    duration: I64,
) -> ct_model::EditResult<()> {
    if duration.0 < 0 {
        return Err(EditError::InvalidTime);
    }
    let cue = lane.cue_mut(id).ok_or(EditError::NotFound)?;
    let span = i128::from(cue.end.ticks()) - i128::from(cue.start.ticks());
    if cue.start < Time::ZERO || span <= 0 || i128::from(duration.0) > span {
        return Err(EditError::InvalidTime);
    }
    let span = i64::try_from(span)
        .map(Time)
        .map_err(|_| EditError::InvalidTime)?;
    let effect = CaptionTypewriter::with_reveal_duration(span, Time(duration.0))
        .ok_or(EditError::InvalidTime)?;
    if cue.typewriter.as_ref() != Some(&effect) {
        // Explicit Set replaces the complete authored/trim-preserved reveal.
        // Root validation still checks every preserved absolute visual key time.
        cue.typewriter = Some(effect);
    }
    Ok(())
}

pub(super) fn clear(lane: &mut CaptionTrack, id: CaptionId) -> ct_model::EditResult<()> {
    let cue = lane.cue_mut(id).ok_or(EditError::NotFound)?;
    if cue.typewriter.is_some() {
        cue.typewriter = None;
    }
    Ok(())
}
