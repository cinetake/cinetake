//! A root viewport's logical options and physical bounds, across DPI changes.
use crate::app::window_observation::{self, WindowBounds};
use egui::{Context, Rect, ViewportCommand, WindowLevel, pos2, vec2};

#[derive(Clone, Debug)]
pub(super) struct Snapshot {
    outer: Option<Rect>,
    inner: Option<Rect>,
    fullscreen: bool,
    maximized: bool,
    minimized: bool,
    decorations: bool,
    transparent: bool,
    resizable: bool,
    level: WindowLevel,
    min_size: egui::Vec2,
}

impl Snapshot {
    pub(super) fn capture(ctx: &Context, observation: Option<&window_observation::State>) -> Self {
        let observed_bounds = observation.and_then(|state| state.region_bounds(ctx));
        let scale = ctx.pixels_per_point();
        let physical = |rect: Rect| Rect::from_min_max(rect.min * scale, rect.max * scale);
        let builder = ctx.viewport(|viewport| viewport.builder.clone());
        ctx.input(|input| {
            let viewport = input.viewport();
            let bounds = observed_bounds.unwrap_or_else(|| WindowBounds {
                // Direct/offscreen callers supply this pass's geometry without a
                // prior native observation. Invalid fresh native data stays absent.
                outer: viewport.outer_rect.map(physical),
                inner: viewport.inner_rect.map(physical),
            });
            Self {
                outer: bounds.outer,
                inner: bounds.inner,
                fullscreen: viewport.fullscreen.unwrap_or(false),
                maximized: viewport.maximized.unwrap_or(false),
                minimized: viewport.minimized.unwrap_or(false),
                decorations: builder.decorations.unwrap_or(true),
                // The native root requests an alpha-capable surface at startup.
                transparent: builder.transparent.unwrap_or(true),
                resizable: builder.resizable.unwrap_or(true),
                level: builder.window_level.unwrap_or(WindowLevel::Normal),
                min_size: builder.min_inner_size.unwrap_or(vec2(960.0, 600.0)),
            }
        })
    }

    pub(super) fn enter(ctx: &Context) {
        for command in [
            ViewportCommand::Fullscreen(false),
            ViewportCommand::Maximized(false),
            ViewportCommand::Minimized(false),
            ViewportCommand::MinInnerSize(vec2(1.0, 1.0)),
            ViewportCommand::Decorations(false),
            ViewportCommand::Resizable(false),
            ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop),
            ViewportCommand::Transparent(true),
            ViewportCommand::Focus,
        ] {
            ctx.send_viewport_cmd(command);
        }
    }

    pub(super) fn restore(&self, ctx: &Context) {
        let scale = ctx.pixels_per_point();
        for command in [
            ViewportCommand::Fullscreen(false),
            ViewportCommand::Maximized(false),
            ViewportCommand::Transparent(self.transparent),
            ViewportCommand::Decorations(self.decorations),
            ViewportCommand::Resizable(self.resizable),
            ViewportCommand::WindowLevel(self.level),
            ViewportCommand::MinInnerSize(self.min_size),
        ] {
            ctx.send_viewport_cmd(command);
        }
        if let Some(inner) = self.inner {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(inner.size() / scale));
        }
        if let Some(outer) = self.outer {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(
                outer.min.x / scale,
                outer.min.y / scale,
            )));
        }
        ctx.send_viewport_cmd(ViewportCommand::Maximized(self.maximized));
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.fullscreen));
        ctx.send_viewport_cmd(ViewportCommand::Minimized(self.minimized));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restoration_uses_physical_bounds_after_native_dpi_and_ui_zoom_change() {
        let ctx = Context::default();
        let mut raw = egui::RawInput::default();
        let info = raw.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
        info.native_pixels_per_point = Some(1.25);
        info.outer_rect = Some(Rect::from_min_size(pos2(-100.0, 30.0), vec2(1000.0, 700.0)));
        info.inner_rect = Some(Rect::from_min_size(pos2(-95.0, 60.0), vec2(990.0, 665.0)));
        info.maximized = Some(true);
        info.fullscreen = Some(true);
        let mut saved = None;
        let mut initial = ctx.run_ui(raw, |ui| saved = Some(Snapshot::capture(ui.ctx(), None)));
        initial.textures_delta.clear();
        let mut raw = egui::RawInput::default();
        raw.viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(2.0);
        let mut output = ctx.run_ui(raw, |ui| saved.as_ref().unwrap().restore(ui.ctx()));
        output.textures_delta.clear();
        let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
        assert!(commands.contains(&ViewportCommand::OuterPosition(pos2(-62.5, 18.75))));
        assert!(commands.contains(&ViewportCommand::InnerSize(vec2(618.75, 415.625))));
        assert!(commands.contains(&ViewportCommand::Fullscreen(true)));
        assert!(commands.contains(&ViewportCommand::Maximized(true)));
        assert!(commands.contains(&ViewportCommand::Decorations(true)));
    }
}
