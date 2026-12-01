//! Explicit visualization of reviewed manual bounds, never word-derived ends.
use super::*;

pub(crate) fn can_preview(app: &EditorApp) -> bool {
    current(app) && state(app).plan.is_some()
}
pub(crate) fn can_clear_preview(app: &EditorApp) -> bool {
    state(app).preview.is_some()
}
pub(crate) fn clear_preview(app: &mut EditorApp) {
    if let Some(owner) = state_mut(app).preview.take() {
        owner.restore(app);
    }
}
pub(crate) fn preview(app: &mut EditorApp) -> bool {
    if !can_preview(app) {
        return false;
    }
    if !state(app).capture.as_ref().unwrap().source_current() {
        state_mut(app).revoke();
        clear_preview(app);
        return false;
    }
    let range = state(app).plan.as_ref().unwrap().range.clone();
    if state(app).preview.as_ref().is_some_and(|owner| {
        owner.displayed() == (range.start, range.end)
            && app.state.timeline.range == Some(owner.displayed())
    }) {
        return false;
    }
    // Retire the old owner's restoration before capturing the next baseline.
    // Segment preview and manual preview may not nest custodians of one range.
    span_review::clear_preview(app);
    clear_preview(app);
    let owner = span_review::ownership::RangeOwner::capture(app, range);
    app.player.pause();
    app.state.timeline.range = Some(owner.displayed());
    state_mut(app).preview = Some(owner);
    true
}
