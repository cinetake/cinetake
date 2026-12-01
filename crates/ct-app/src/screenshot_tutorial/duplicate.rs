//! Duplicate only draft values; source pixels/pins remain shared and immutable.
use ct_model::Time;

use super::{MAX_STEPS, Review};
use crate::EditorApp;

impl Review {
    fn duplicate_target(&self, app: &EditorApp, selected: usize) -> Option<(usize, Time)> {
        if self.busy()
            || !self.current(app)
            || self.steps.len() >= MAX_STEPS
            || self.selected != selected
        {
            return None;
        }
        self.steps.get(selected)?;
        let after = selected.checked_add(1)?;
        let ticks = self
            .steps
            .iter()
            .take(after)
            .try_fold(0i64, |ticks, step| ticks.checked_add(step.duration.ticks()))?;
        (ticks >= 0).then_some((after, Time(ticks)))
    }

    pub(super) fn can_duplicate(&self, app: &EditorApp) -> bool {
        self.duplicate_target(app, self.selected).is_some()
    }

    /// Recheck concrete selected index and the strong review stamp at execution.
    /// Refusal does not retire a preview, finish typing or touch any source/job.
    pub(super) fn duplicate_selected(&mut self, app: &EditorApp, selected: usize) -> bool {
        let Some((after, preview_time)) = self.duplicate_target(app, selected) else {
            return false;
        };
        let Some(copy) = self.steps.get(selected).cloned() else {
            return false;
        };
        self.steps.insert(after, copy);
        self.selected = after;
        self.preview_time = preview_time;
        // Use the existing isolated preview retirement path. The next UI pass
        // rebuilds the composition from draft values, without source acquisition.
        self.preview = None;
        true
    }
}

#[cfg(all(test, windows))]
mod tests;
