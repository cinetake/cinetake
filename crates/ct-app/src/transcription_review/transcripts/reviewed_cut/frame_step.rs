//! Explicit draft-boundary steps; no word inference, snapping or editor seek.
use super::{Boundary, current, set_boundary, state};
use crate::EditorApp;
use ct_model::Time;

pub(super) fn target(app: &EditorApp, boundary: Boundary, forward: bool) -> Option<Time> {
    if !current(app) {
        return None;
    }
    let value = match boundary {
        Boundary::Start => state(app).start?,
        Boundary::End => state(app).end?,
    };
    let frame = app
        .root_project()
        .settings
        .frame_rate
        .frame_duration()
        .ticks();
    if frame <= 0 {
        return None;
    }
    let ticks = if forward {
        value.ticks().checked_add(frame)?
    } else {
        value.ticks().checked_sub(frame)?
    };
    (ticks >= 0).then_some(Time::from_ticks(ticks))
}

pub(super) fn step(app: &mut EditorApp, boundary: Boundary, forward: bool) -> bool {
    let Some(value) = target(app, boundary, forward) else {
        return false;
    };
    // Reuse ordinary boundary changes: revoke confirmation and owned previews,
    // then validate the complete proposed range before it can ever be applied.
    set_boundary(app, boundary, value)
}
