//! Bounded navigation through the existing ordered suggestions; never an edit.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Previous,
    Next,
}

pub(super) fn selected(ranges: &[Range<Time>], selection: Option<(Time, Time)>) -> Option<usize> {
    let (start, end) = selection?;
    ranges
        .iter()
        .position(|range| range.start == start && range.end == end)
}

pub(super) fn index(
    ranges: &[Range<Time>],
    selection: Option<(Time, Time)>,
    direction: Direction,
) -> Option<usize> {
    match (selected(ranges, selection), direction) {
        (Some(current), Direction::Previous) => current.checked_sub(1),
        (Some(current), Direction::Next) => (current + 1 < ranges.len()).then_some(current + 1),
        (None, Direction::Next) => (!ranges.is_empty()).then_some(0),
        (None, Direction::Previous) => None,
    }
}

fn current(app: &EditorApp) -> bool {
    app.silence_review.phase == Phase::Ready
        && app
            .silence_review
            .job
            .as_ref()
            .is_some_and(|job| Some(&job.stamp) == identity::current(app).as_ref())
}

pub(super) fn selected_result(app: &EditorApp) -> Option<usize> {
    current(app)
        .then(|| selected(&app.silence_review.ranges, app.state.timeline.range))
        .flatten()
}

pub(super) fn target(app: &EditorApp, direction: Direction) -> Option<usize> {
    current(app)
        .then(|| {
            index(
                &app.silence_review.ranges,
                app.state.timeline.range,
                direction,
            )
        })
        .flatten()
}

pub fn navigate(app: &mut EditorApp, direction: Direction) {
    if let Some(index) = target(app, direction) {
        // select rechecks freshness at the command boundary and changes only the
        // current view, just like a direct result-row click.
        select(app, index);
    }
}

#[cfg(test)]
mod tests;
