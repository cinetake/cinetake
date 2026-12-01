//! Workspace commands shared by canvas controls and the command palette.
use super::{CanvasMode, CanvasZoom, set_mode};
use crate::app::EditorApp;
use ct_i18n::tr;
use egui::Context;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Mode(CanvasMode),
    Zoom(CanvasZoom),
    ToggleSafeAreas,
    ToggleSnapGuides,
    ResetCrop,
    ClosePreview,
}

impl Command {
    pub const ALL: [Self; 14] = [
        Self::Mode(CanvasMode::Select),
        Self::Mode(CanvasMode::Pan),
        Self::Mode(CanvasMode::Crop),
        Self::Zoom(CanvasZoom::Fit),
        Self::Zoom(CanvasZoom::Percent(25)),
        Self::Zoom(CanvasZoom::Percent(50)),
        Self::Zoom(CanvasZoom::Percent(75)),
        Self::Zoom(CanvasZoom::Percent(100)),
        Self::Zoom(CanvasZoom::Percent(150)),
        Self::Zoom(CanvasZoom::Percent(200)),
        Self::ToggleSafeAreas,
        Self::ToggleSnapGuides,
        Self::ResetCrop,
        Self::ClosePreview,
    ];

    pub fn label(self) -> String {
        tr(match self {
            Self::Mode(CanvasMode::Select) => "canvas-mode-select",
            Self::Mode(CanvasMode::Pan) => "canvas-mode-pan",
            Self::Mode(CanvasMode::Crop) => "canvas-mode-crop",
            Self::Zoom(zoom) => return zoom.label(),
            Self::ToggleSafeAreas => "canvas-safe-areas",
            Self::ToggleSnapGuides => "canvas-snap-guides",
            Self::ResetCrop => "canvas-crop-reset",
            Self::ClosePreview => "media-close-preview",
        })
    }

    pub fn stable_id(self) -> String {
        match self {
            Self::Mode(CanvasMode::Select) => "canvas.select".into(),
            Self::Mode(CanvasMode::Pan) => "canvas.pan".into(),
            Self::Mode(CanvasMode::Crop) => "canvas.crop".into(),
            Self::Zoom(CanvasZoom::Fit) => "canvas.zoom.fit".into(),
            Self::Zoom(CanvasZoom::Percent(percent)) => format!("canvas.zoom.{percent}"),
            Self::ToggleSafeAreas => "canvas.safe-areas".into(),
            Self::ToggleSnapGuides => "canvas.snap-guides".into(),
            Self::ResetCrop => "canvas.crop.reset".into(),
            Self::ClosePreview => "media.preview.close".into(),
        }
    }

    pub fn enabled(self, app: &EditorApp) -> bool {
        match self {
            Self::ClosePreview => app.preview.is_some(),
            Self::ResetCrop => app.preview.is_none() && crate::ui::stage::can_reset_crop(app),
            _ => app.preview.is_none(),
        }
    }

    pub fn execute(self, app: &mut EditorApp, _ctx: &Context) {
        if !self.enabled(app) {
            return;
        }
        app.finish_live_edit();
        match self {
            Self::Mode(mode) => set_mode(app, mode),
            Self::Zoom(zoom) => {
                let state = &mut app.state.canvas;
                state.drag = None;
                state.crop_drag = None;
                state.pan_drag = None;
                state.guides = [None; 2];
                state.zoom = zoom;
                if zoom == CanvasZoom::Fit {
                    state.pan = [0.0; 2];
                }
            }
            Self::ToggleSafeAreas => app.state.canvas.safe_areas = !app.state.canvas.safe_areas,
            Self::ToggleSnapGuides => app.state.canvas.snap_guides = !app.state.canvas.snap_guides,
            Self::ResetCrop => crate::ui::stage::reset_crop(app),
            Self::ClosePreview => app.close_preview(),
        }
    }
}
