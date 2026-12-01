//! Root-window observations use backend input, never an invented native acknowledgement.

use egui::{Context, RawInput, Rect, ViewportId, ViewportInfo};

#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Snapshot {
    /// Physical bounds, rounded at each edge to the nearest pixel (ties away from zero).
    pub outer: Rect,
    pub inner: Rect,
    pub native_scale: f32,
    /// Zoom used by the backend to express this input's logical rectangles.
    pub zoom: f32,
    /// One root backend-input observation, not a UI pass or native command receipt.
    pub generation: u64,
    pub maximized: Option<bool>,
    pub minimized: Option<bool>,
    pub fullscreen: Option<bool>,
}

#[derive(Default)]
pub(crate) struct WindowBounds {
    pub outer: Option<Rect>,
    pub inner: Option<Rect>,
}

struct Observed {
    viewport: ViewportInfo,
    zoom: f32,
    frame: u64,
}

impl Observed {
    fn scale(&self) -> Option<f32> {
        let native = self.viewport.native_pixels_per_point?;
        let scale = native * self.zoom;
        (positive_finite(native) && positive_finite(self.zoom) && positive_finite(scale))
            .then_some(scale)
    }

    fn bounds(&self) -> WindowBounds {
        let Some(scale) = self.scale() else {
            return WindowBounds::default();
        };
        WindowBounds {
            outer: self
                .viewport
                .outer_rect
                .and_then(|rect| physical(rect, scale)),
            inner: self
                .viewport
                .inner_rect
                .and_then(|rect| physical(rect, scale)),
        }
    }
}

#[derive(Default)]
pub(crate) struct State {
    generation: u64,
    observed: Option<Observed>,
}

impl State {
    /// eframe calls this after sampling the window, before egui applies pending zoom.
    pub(crate) fn observe(&mut self, ctx: &Context, raw: &RawInput) {
        if raw.viewport_id != ViewportId::ROOT {
            return;
        }
        self.generation += 1;
        self.observed = raw
            .viewports
            .get(&ViewportId::ROOT)
            .map(|viewport| Observed {
                viewport: viewport.clone(),
                zoom: ctx.zoom_factor(),
                frame: ctx.cumulative_frame_nr_for(ViewportId::ROOT),
            });
    }

    fn current(&self, ctx: &Context) -> Option<&Observed> {
        let observed = self.observed.as_ref()?;
        (ctx.viewport_id() == ViewportId::ROOT
            && observed.frame == ctx.cumulative_frame_nr_for(ViewportId::ROOT))
        .then_some(observed)
    }

    /// Current editor monitor in physical pixels, independent of pending UI zoom.
    /// Positions are not required, so this also works with positionless backends.
    pub(crate) fn monitor_size(&self, ctx: &Context) -> Option<[u32; 2]> {
        let observed = self.current(ctx)?;
        // egui-winit divides the physical monitor size by this pre-pass scale.
        // egui can apply a pending zoom before UI without rescaling monitor_size.
        physical_monitor(observed.viewport.monitor_size?, observed.scale()?)
    }

    /// The restore commands can use either available physical rectangle. A
    /// current observation with missing data must not be rescaled by the UI zoom.
    pub(crate) fn region_bounds(&self, ctx: &Context) -> Option<WindowBounds> {
        self.current(ctx).map(Observed::bounds)
    }

    /// Only the current root input can supply a recorder's starting bounds.
    #[cfg(any(windows, test))]
    pub(crate) fn capture(&self, ctx: &Context) -> Option<Snapshot> {
        let observed = self.current(ctx)?;
        let viewport = &observed.viewport;
        // The incoming rectangles still use the backend's pre-pass zoom, even if
        // this UI pass has already applied a new zoom or is a repeated pass.
        let bounds = observed.bounds();
        Some(Snapshot {
            outer: bounds.outer?,
            inner: bounds.inner?,
            native_scale: viewport.native_pixels_per_point?,
            zoom: observed.zoom,
            generation: self.generation,
            maximized: viewport.maximized,
            minimized: viewport.minimized,
            fullscreen: viewport.fullscreen,
        })
    }
}

fn positive_finite(value: f32) -> bool {
    value.is_finite() && value > 0.0
}

fn physical(rect: Rect, scale: f32) -> Option<Rect> {
    if !rect.is_finite() || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return None;
    }
    let scaled = rect * scale;
    if !scaled.is_finite() {
        return None;
    }
    let rounded = Rect::from_min_max(scaled.min.round(), scaled.max.round());
    (rounded.width() > 0.0 && rounded.height() > 0.0).then_some(rounded)
}

fn physical_monitor(size: egui::Vec2, scale: f32) -> Option<[u32; 2]> {
    if !size.is_finite() || size.x <= 0.0 || size.y <= 0.0 || !positive_finite(scale) {
        return None;
    }
    // Recover whole pixels using f64 to avoid a saturating float-to-u32 cast.
    let dimensions = [size.x, size.y].map(|value| (f64::from(value) * f64::from(scale)).round());
    if dimensions
        .iter()
        .any(|value| !value.is_finite() || !(1.0..=f64::from(u32::MAX)).contains(value))
    {
        return None;
    }
    Some([dimensions[0] as u32, dimensions[1] as u32])
}

#[cfg(test)]
mod tests;
