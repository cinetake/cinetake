//! Preserve the existing motion progress origin exactly while changing its span.
use super::super::protocol::{Edit, EditResult, valid_progress_duration};
use super::progress_timing;
use ct_model::{ClipId, EditError, Time, Timeline};

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    duration: Time,
) -> ct_model::EditResult<bool> {
    if !valid_progress_duration(duration.ticks()) {
        return Err(EditError::InvalidTime);
    }
    let clip = progress_timing::target(timeline, id)?;
    if clip.timed_layout.is_some() {
        return Err(EditError::UnsupportedGroup(
            "motion timing requires explicit timed-layout Detach".into(),
        ));
    }
    let path = clip
        .transform
        .motion_path
        .as_mut()
        .ok_or(EditError::NotFound)?;
    let first = path
        .progress
        .keyframes
        .first()
        .ok_or(EditError::InvalidTime)?
        .time;
    progress_timing::retime(&mut path.progress, first, duration)
}
pub(super) fn apply(timeline: &mut Timeline, edit: &Edit) -> ct_model::EditResult<EditResult> {
    let Edit::SetClipMotionPathDuration { clip, duration } = edit else {
        unreachable!("path duration edit")
    };
    set(timeline, ClipId(clip.0), Time(duration.0))?;
    Ok(EditResult::SetClipMotionPathDuration { clip: *clip })
}
