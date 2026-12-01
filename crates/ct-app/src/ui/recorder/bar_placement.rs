//! Initial placement of the compact bar; only the native adapter knows about HWNDs.

use ct_capture::region::Monitor;
use egui::{Context, ViewportCommand, pos2, vec2};

pub(super) fn place(
    ctx: &Context,
    handle: Option<usize>,
    monitor: impl FnOnce(usize) -> Option<Monitor>,
) {
    let Some(monitor) = handle.and_then(monitor) else {
        // A size without its desktop origin cannot locate a secondary display.
        return;
    };
    // egui-winit applies native DPI and UI zoom together to OuterPosition. The
    // native snapshot is physical, so divide by that full scale exactly once.
    let scale = ctx.pixels_per_point();
    let origin = pos2(monitor.origin[0] as f32, monitor.origin[1] as f32) / scale;
    let size = vec2(monitor.size[0] as f32, monitor.size[1] as f32) / scale;
    let x = origin.x + ((size.x - super::BAR_SIZE[0]) / 2.0).max(0.0);
    let y = origin.y + 12.0_f32.min((size.y - super::BAR_SIZE[1]).max(0.0));
    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(x, y)));
}

#[cfg(test)]
mod tests;
