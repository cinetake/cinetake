//! Workspace coordinates are independent of the saved composition and its camera.
use crate::ui::canvas::{CanvasZoom, canvas_rect};
use egui::{Pos2, Rect, Vec2, vec2};

#[derive(Debug, Clone, Copy)]
pub struct View {
    pub rect: Rect,
    pub scale: f32,
}
impl View {
    pub fn new(area: Rect, canvas: [u32; 2], zoom: CanvasZoom, ppp: f32, pan: [f32; 2]) -> Self {
        let zoom = match zoom {
            CanvasZoom::Fit => None,
            CanvasZoom::Percent(percent) => Some(percent as f32 / 100.0 / ppp.max(0.01)),
        };
        let rect = canvas_rect(area, canvas, zoom);
        let scale = (rect.width() / canvas[0].max(1) as f32).max(0.0001);
        Self {
            rect: rect.translate(vec2(pan[0], pan[1]) * scale),
            scale,
        }
    }
    pub fn to_screen(self, p: [f32; 2]) -> Pos2 {
        self.rect.min + vec2(p[0], p[1]) * self.scale
    }
    pub fn to_canvas(self, p: Pos2) -> [f32; 2] {
        let p = (p - self.rect.min) / self.scale;
        [p.x, p.y]
    }
    pub fn pan_after(self, base: [f32; 2], delta: Vec2) -> [f32; 2] {
        [
            base[0] + delta.x / self.scale,
            base[1] + delta.y / self.scale,
        ]
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PanDrag {
    pub start: Pos2,
    pub base: [f32; 2],
    pub button: egui::PointerButton,
}
