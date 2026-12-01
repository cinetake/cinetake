//! At most 64 explicit original-report ranges, applied as one atomic root edit.
use super::*;
use crate::silence_review::batch::budget;
use std::collections::BTreeMap;

pub const MAX_MARKED: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchError {
    Cut(CutError),
    Empty,
    Limit,
    Overlap,
    Source,
    Edit,
}
impl From<CutError> for BatchError {
    fn from(error: CutError) -> Self {
        Self::Cut(error)
    }
}
impl BatchError {
    pub fn key(self) -> Option<&'static str> {
        match self {
            Self::Cut(CutError::Stale) => Some("composition-silence-stale"),
            Self::Cut(CutError::Locked) => Some("composition-silence-locked"),
            Self::Cut(other) => Some(other.key()),
            Self::Empty => Some("composition-silence-batch-empty"),
            Self::Limit => Some("composition-silence-batch-limit"),
            Self::Overlap => Some("composition-silence-batch-overlap"),
            Self::Source => Some("composition-silence-batch-source"),
            Self::Edit => None, // Existing model-edit error notification remains.
        }
    }
}

#[derive(Default)]
pub(super) struct Marked {
    ranges: BTreeMap<usize, Range<Time>>,
    accepted: Option<Arc<engine::Report>>,
    charge: Option<budget::Charge>,
}
impl Marked {
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }
    fn matches(&self, report: &Arc<engine::Report>) -> bool {
        self.accepted.as_ref().map_or_else(
            || self.ranges.is_empty(),
            |accepted| Arc::ptr_eq(accepted, report),
        )
    }
}

pub fn marked_count(app: &EditorApp) -> usize {
    app.silence_review.composition.marked.ranges.len()
}
pub fn marked_ranges(app: &EditorApp) -> impl Iterator<Item = (usize, &Range<Time>)> {
    app.silence_review
        .composition
        .marked
        .ranges
        .iter()
        .map(|(index, range)| (*index, range))
}
pub fn current_index(app: &EditorApp) -> Result<usize, BatchError> {
    if !fresh(app) {
        return Err(CutError::Stale.into());
    }
    let review = &app.silence_review.composition;
    if !review
        .marked
        .matches(review.report.as_ref().ok_or(CutError::Stale)?)
    {
        return Err(CutError::Stale.into());
    }
    let index = review.selected.ok_or(CutError::Range)?;
    review
        .report
        .as_ref()
        .and_then(|report| report.candidates.get(index))
        .ok_or(CutError::Range)?;
    Ok(index)
}

/// Pure eligibility: no filesystem, serializer, project clone or edit simulation.
pub fn can_mark(app: &EditorApp) -> Result<(), BatchError> {
    let index = current_index(app)?;
    let range = current_cut(app)?;
    let review = &app.silence_review.composition;
    let marked = &review.marked;
    if !marked.matches(review.report.as_ref().ok_or(CutError::Stale)?) {
        return Err(CutError::Stale.into());
    }
    let count = marked.ranges.len() + usize::from(!marked.ranges.contains_key(&index));
    if count > MAX_MARKED || marked.charge.is_some_and(|charge| !charge.admit(count)) {
        return Err(BatchError::Limit);
    }
    if marked
        .ranges
        .iter()
        .any(|(&other, saved)| other != index && overlaps(saved, &range))
    {
        return Err(BatchError::Overlap);
    }
    Ok(())
}

pub fn mark_current(app: &mut EditorApp) -> Result<bool, BatchError> {
    can_mark(app)?;
    let index = current_index(app)?;
    let range = current_cut(app)?;
    if app.silence_review.composition.marked.ranges.get(&index) == Some(&range) {
        return Ok(false);
    }
    let marked = &app.silence_review.composition.marked;
    let charge = match marked.charge {
        Some(charge) => charge,
        None => budget::measure(app.root_project(), &app.project().timeline)
            .map_err(|()| BatchError::Limit)?,
    };
    let count = marked.ranges.len() + usize::from(!marked.ranges.contains_key(&index));
    if !charge.admit(count) {
        return Err(BatchError::Limit);
    }
    let review = &mut app.silence_review.composition;
    review.marked.accepted = review.report.clone();
    review.marked.charge = Some(charge);
    review.marked.ranges.insert(index, range);
    Ok(true)
}
pub fn remove_current(app: &mut EditorApp) -> Result<bool, BatchError> {
    let index = current_index(app)?;
    Ok(app
        .silence_review
        .composition
        .marked
        .ranges
        .remove(&index)
        .is_some())
}
pub fn clear(app: &mut EditorApp) -> bool {
    if marked_count(app) == 0 {
        return false;
    }
    app.silence_review.composition.marked.ranges.clear();
    true
}
pub fn can_apply(app: &EditorApp) -> Result<(), BatchError> {
    if !fresh(app) {
        return Err(CutError::Stale.into());
    }
    if app.doc.editor.is_scope_locked() || !unlocked(&app.project().timeline) {
        return Err(CutError::Locked.into());
    }
    let review = &app.silence_review.composition;
    let report = review.report.as_ref().ok_or(CutError::Stale)?;
    let marked = &review.marked;
    let count = marked.ranges.len();
    if count == 0 {
        return Err(BatchError::Empty);
    }
    if count > MAX_MARKED || marked.charge.is_none_or(|charge| !charge.admit(count)) {
        return Err(BatchError::Limit);
    }
    if !marked.matches(report) {
        return Err(CutError::Stale.into());
    }
    for (&index, range) in &marked.ranges {
        let bounds = &report.candidates.get(index).ok_or(CutError::Range)?.cut;
        if range.start < bounds.start
            || range.end > bounds.end
            || i128::from(range.end.ticks()) - i128::from(range.start.ticks())
                < i128::from(ct_model::timeline::MIN_CLIP_DURATION.ticks())
        {
            return Err(CutError::Range.into());
        }
    }
    let ranges = ordered(app);
    if ranges.windows(2).any(|pair| overlaps(&pair[0], &pair[1])) {
        return Err(BatchError::Overlap);
    }
    Ok(())
}

pub fn apply_marked(app: &mut EditorApp) -> Result<(), BatchError> {
    can_apply(app)?;
    if !sources_current(app) {
        return Err(BatchError::Source);
    }
    app.finish_live_edit();
    can_apply(app)?;
    if !sources_current(app) {
        return Err(BatchError::Source);
    }
    let ranges = ordered(app);
    let earliest = ranges[0].start;
    let charge = app
        .silence_review
        .composition
        .marked
        .charge
        .ok_or(BatchError::Limit)?;
    let mut budget = budget::Budget::new(charge);
    let mut failure = None;
    let changed = app.edit(&ct_i18n::tr("composition-silence-batch-apply"), |project| {
        for range in ranges.iter().rev() {
            if budget.charge(&project.timeline).is_err() {
                failure = Some(BatchError::Limit);
                return Err(ct_model::EditError::Nothing);
            }
            if !unlocked(&project.timeline) {
                failure = Some(CutError::Locked.into());
                return Err(ct_model::EditError::Nothing);
            }
            if let Err(error) = cuts::check_outside(&project.timeline, range) {
                failure = Some(error.into());
                return Err(ct_model::EditError::Nothing);
            }
            project
                .timeline
                .delete_range(range.start, range.end, None, true)?;
        }
        Ok(())
    });
    if changed.is_none() {
        return Err(failure.unwrap_or(BatchError::Edit));
    }
    super::applied(app, earliest);
    Ok(())
}

fn overlaps(a: &Range<Time>, b: &Range<Time>) -> bool {
    a.start < b.end && b.start < a.end
}
fn ordered(app: &EditorApp) -> Vec<Range<Time>> {
    let mut ranges: Vec<_> = app
        .silence_review
        .composition
        .marked
        .ranges
        .values()
        .cloned()
        .collect();
    ranges.sort_unstable_by_key(|range| (range.start, range.end));
    ranges
}

#[cfg(test)]
mod tests;
