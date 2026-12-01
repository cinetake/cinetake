use super::*;
use ct_model::EditError;

pub fn apply_marked(app: &mut EditorApp) -> Result<(), BatchError> {
    can_apply(app)?;
    app.finish_live_edit();
    can_apply(app)?;
    let ranges = ordered(app);
    let earliest = ranges[0].start;
    let mut budget =
        budget::Budget::new(app.silence_review.marked.charge.ok_or(BatchError::Limit)?);
    let mut failure = None;
    // One root snapshot contains every tentative deletion. Later ranges retain
    // their original coordinates; no earlier boundary is shifted before use.
    let result = app.edit(&ct_i18n::tr("silence-batch-apply"), |project| {
        for range in ranges.iter().rev() {
            if budget.charge(&project.timeline).is_err() {
                failure = Some(BatchError::Limit);
                return Err(EditError::Nothing);
            }
            if let Err(error) = cuts::check_outside(&project.timeline, range) {
                failure = Some(BatchError::Cut(error));
                return Err(EditError::Nothing);
            }
            project
                .timeline
                .delete_range(range.start, range.end, None, true)?;
        }
        Ok(())
    });
    if result.is_none() {
        return Err(failure.unwrap_or(BatchError::Edit));
    }
    app.preview = None;
    app.player.pause();
    app.state.preview_time = None;
    app.state.timeline.range = None;
    app.state.playhead = earliest;
    app.prune_selection();
    app.silence_review.invalidate(Phase::Stale);
    Ok(())
}
