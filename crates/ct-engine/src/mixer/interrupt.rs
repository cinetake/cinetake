//! Explicit cancellation result for one discarded audio render.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderInterrupted;

use std::cell::Cell;

/// A render and all nested groups share one sticky cancellation request.
pub(crate) struct RenderControl<'a> {
    requested: &'a dyn Fn() -> bool,
    interrupted: Cell<bool>,
}

fn never_requested() -> bool {
    false
}

impl<'a> RenderControl<'a> {
    pub(crate) fn new(requested: &'a dyn Fn() -> bool) -> Self {
        Self {
            requested,
            interrupted: Cell::new(false),
        }
    }

    pub(crate) fn never() -> Self {
        Self::new(&never_requested)
    }

    pub(crate) fn poll(&self) -> bool {
        if !self.interrupted.get() && (self.requested)() {
            self.cancel();
        }
        self.interrupted.get()
    }

    pub(crate) fn cancel(&self) {
        self.interrupted.set(true);
    }
}
