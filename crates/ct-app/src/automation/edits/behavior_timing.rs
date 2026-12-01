//! Only the selected existing behavior row's admitted progress clocks.
use super::super::protocol::{Edit, EditResult, valid_behavior_timing};
use super::progress_timing;
use ct_model::{ClipId, EditError, Time, Timeline};

pub(super) fn set(
    timeline: &mut Timeline,
    id: ClipId,
    index: u64,
    start: Time,
    duration: Time,
) -> ct_model::EditResult<bool> {
    if !valid_behavior_timing(start.ticks(), duration.ticks()) {
        return Err(EditError::InvalidTime);
    }
    let clip = progress_timing::target(timeline, id)?;
    let index = usize::try_from(index).map_err(|_| EditError::NotFound)?;
    let row = clip
        .transform
        .behaviors
        .get_mut(index)
        .ok_or(EditError::NotFound)?;
    // Behavior timing is independent of any actual saved layout recipe.
    progress_timing::retime(&mut row.progress, start, duration)
}
pub(super) fn apply(timeline: &mut Timeline, edit: &Edit) -> ct_model::EditResult<EditResult> {
    let Edit::SetClipBehaviorTiming {
        clip,
        index,
        start,
        duration,
    } = edit
    else {
        unreachable!("behavior timing edit")
    };
    set(
        timeline,
        ClipId(clip.0),
        index.0,
        Time(start.0),
        Time(duration.0),
    )?;
    Ok(EditResult::SetClipBehaviorTiming {
        clip: *clip,
        index: *index,
    })
}
