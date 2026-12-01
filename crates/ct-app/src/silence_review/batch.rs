//! Explicitly included inward ranges, tied to one accepted analysis generation.
use super::*;
use std::collections::BTreeMap;

mod apply;
pub(in crate::silence_review) mod budget;
pub use apply::apply_marked;

pub const MAX_MARKED: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchError {
    Cut(CutError),
    Empty,
    Limit,
    Overlap,
    /// The existing edit transaction has already reported a model error.
    Edit,
}

impl BatchError {
    pub fn key(self) -> Option<&'static str> {
        match self {
            Self::Cut(error) => Some(error.key()),
            Self::Empty => Some("silence-batch-empty"),
            Self::Limit => Some("silence-batch-limit"),
            Self::Overlap => Some("silence-batch-overlap"),
            Self::Edit => None,
        }
    }
}

impl From<CutError> for BatchError {
    fn from(error: CutError) -> Self {
        Self::Cut(error)
    }
}

#[derive(Default)]
pub(super) struct Marked {
    pub(super) ranges: BTreeMap<usize, Range<Time>>,
    charge: Option<budget::Charge>,
}

impl Marked {
    pub(super) fn reset(&mut self) {
        self.ranges.clear();
        self.charge = None;
    }
}

/// Unlike navigation, the current candidate may contain an inward selection.
pub fn current_index(app: &EditorApp) -> Result<usize, BatchError> {
    let (_, bounds) = cuts::draft(app)?;
    app.silence_review
        .ranges
        .iter()
        .position(|range| *range == bounds)
        .ok_or(BatchError::Cut(CutError::Range))
}

/// Retained marks remain inspectable after rejected Apply, until normal invalidation.
pub fn marked_ranges(app: &EditorApp) -> impl Iterator<Item = (usize, &Range<Time>)> {
    app.silence_review
        .marked
        .ranges
        .iter()
        .map(|(index, range)| (*index, range))
}

pub fn marked_count(app: &EditorApp) -> usize {
    app.silence_review.marked.ranges.len()
}

/// Cheap enabled query: never serializes, clones a project or simulates edits.
pub fn can_mark(app: &EditorApp) -> Result<(), BatchError> {
    let index = current_index(app)?;
    let range = current_cut(app)?;
    let marked = &app.silence_review.marked;
    let count = marked.ranges.len() + usize::from(!marked.ranges.contains_key(&index));
    if count > MAX_MARKED || marked.charge.is_some_and(|charge| !charge.admit(count)) {
        return Err(BatchError::Limit);
    }
    if marked
        .ranges
        .iter()
        .any(|(other, saved)| *other != index && overlaps(saved, &range))
    {
        return Err(BatchError::Overlap);
    }
    Ok(())
}

pub fn mark_current(app: &mut EditorApp) -> Result<(), BatchError> {
    can_mark(app)?;
    let index = current_index(app)?;
    let range = current_cut(app)?;
    let charge = match app.silence_review.marked.charge {
        Some(charge) => charge,
        None => budget::measure(app.root_project(), &app.project().timeline)
            .map_err(|()| BatchError::Limit)?,
    };
    let marked = &mut app.silence_review.marked;
    let count = marked.ranges.len() + usize::from(!marked.ranges.contains_key(&index));
    if !charge.admit(count) {
        return Err(BatchError::Limit);
    }
    marked.charge = Some(charge);
    marked.ranges.insert(index, range);
    Ok(())
}

pub fn remove_current(app: &mut EditorApp) -> Result<bool, BatchError> {
    let index = current_index(app)?;
    Ok(app.silence_review.marked.ranges.remove(&index).is_some())
}

/// Clearing marks is a view action, and may also discard retained stale marks.
pub fn clear_marked(app: &mut EditorApp) {
    app.silence_review.marked.ranges.clear();
}

pub fn can_apply(app: &EditorApp) -> Result<(), BatchError> {
    cuts::ensure_fresh(app)?;
    cuts::source_unlocked(app)?;
    let marked = &app.silence_review.marked;
    let count = marked.ranges.len();
    if count == 0 {
        return Err(BatchError::Empty);
    }
    if count > MAX_MARKED || marked.charge.is_none_or(|charge| !charge.admit(count)) {
        return Err(BatchError::Limit);
    }
    for (&index, range) in &marked.ranges {
        let Some(candidate) = app.silence_review.ranges.get(index) else {
            return Err(CutError::Range.into());
        };
        if range.start < Time::ZERO
            || range.start >= range.end
            || range.start < candidate.start
            || range.end > candidate.end
        {
            return Err(CutError::Range.into());
        }
    }
    let ordered = ordered(app);
    if ordered.windows(2).any(|pair| overlaps(&pair[0], &pair[1])) {
        return Err(BatchError::Overlap);
    }
    Ok(())
}

fn overlaps(a: &Range<Time>, b: &Range<Time>) -> bool {
    a.start < b.end && b.start < a.end
}

fn ordered(app: &EditorApp) -> Vec<Range<Time>> {
    let mut ranges: Vec<_> = app.silence_review.marked.ranges.values().cloned().collect();
    ranges.sort_unstable_by_key(|range| (range.start, range.end));
    ranges
}
