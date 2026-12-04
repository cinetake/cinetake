//! Small font-demand and lifecycle tests. No device, project or settings I/O.
use super::*;

mod bidi;
mod lifecycle;
mod pure;
mod repaint;

fn settle(ctx: &Context) {
    // egui intentionally follows one request with two passes. Drain that bounded
    // startup work without a timer or a host window before testing new demand.
    for _ in 0..8 {
        ctx.run_ui(Default::default(), |_| {})
            .drop_without_applying_deltas();
    }
    assert!(
        !ctx.has_requested_repaint(),
        "empty egui context must settle"
    );
}
