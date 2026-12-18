//! Pick a live HWND by its physical frame, without capturing or activating it.
use crate::theme::brand;
use ct_capture::win::{self, WindowFrame, WindowInfo};
use ct_i18n::tr;
use egui::{Color32, Context, FontId, Key, Pos2, Rect, Stroke, StrokeKind, Ui, pos2, vec2};
use std::time::{Duration, Instant};

const REFRESH: Duration = Duration::from_millis(250);

pub(super) struct Picker {
    pub origin: [i32; 2],
    pub size: [u32; 2],
    pub owner: Option<usize>,
    screens: Vec<Rect>,
    frames: Vec<WindowFrame>,
    opened: Instant,
    refreshed: Instant,
    keyboard: Option<usize>,
}

fn bounds([x, y]: [i32; 2], [w, h]: [u32; 2]) -> Rect {
    Rect::from_min_size(pos2(x as f32, y as f32), vec2(w as f32, h as f32))
}

impl Picker {
    pub fn new(
        ctx: &Context,
        owner: Option<usize>,
        preview: Option<Vec<WindowFrame>>,
    ) -> Result<Self, String> {
        if let Some(mut frames) = preview {
            frames.retain(|f| Some(f.window.handle) != owner);
            let size = ctx.viewport_rect().size() * ctx.pixels_per_point();
            return Ok(Self {
                origin: [0, 0],
                size: [size.x.round() as u32, size.y.round() as u32],
                owner: None,
                screens: Vec::new(),
                frames,
                opened: Instant::now(),
                refreshed: Instant::now(),
                keyboard: None,
            });
        }
        let owner = owner.ok_or_else(|| tr("recorder-window-display"))?;
        let (origin, size) = win::desktop_bounds();
        let limit = ctx.input(|i| i.max_texture_side);
        if owner == 0 || size.iter().any(|&s| s == 0 || s as usize > limit) {
            return Err(tr("recorder-window-display"));
        }
        let screens = win::monitors()
            .into_iter()
            .map(|m| bounds(m.origin, [m.width, m.height]))
            .collect();
        Ok(Self {
            origin,
            size,
            owner: Some(owner),
            screens,
            frames: win::window_frames(owner),
            opened: Instant::now(),
            refreshed: Instant::now(),
            keyboard: None,
        })
    }

    fn at(&self, pointer: Option<Pos2>) -> Option<&WindowFrame> {
        self.frames.iter().find(|frame| {
            if let Some(handle) = self.keyboard {
                return frame.window.handle == handle;
            }
            let rect = bounds(frame.origin, frame.size);
            pointer.is_some_and(|p| rect.contains(p) && p.x < rect.max.x && p.y < rect.max.y)
        })
    }

    pub fn show(&mut self, ui: &mut Ui) -> Result<Option<WindowInfo>, String> {
        let ctx = ui.ctx();
        let area = ctx.viewport_rect();
        let scale = ctx.pixels_per_point();
        let desktop = bounds(self.origin, self.size);
        if (area.size() * scale - desktop.size()).abs().max_elem() > 2.0 {
            if self.opened.elapsed() < Duration::from_secs(2) {
                ctx.request_repaint();
                return Ok(None);
            }
            return Err(tr("recorder-window-display"));
        }
        let local =
            |r: Rect| (r.translate(-desktop.min.to_vec2()) / scale).translate(area.min.to_vec2());
        let (pointer, moved, click, cycle, accept) = ctx.input(|i| {
            (
                i.pointer
                    .hover_pos()
                    .map(|p| desktop.min + (p - area.min) * scale),
                i.pointer.delta() != egui::Vec2::ZERO,
                i.pointer.primary_clicked(),
                i.key_pressed(Key::Tab),
                i.key_pressed(Key::Enter),
            )
        });
        if moved {
            self.keyboard = None;
        }
        if cycle && !self.frames.is_empty() {
            let current = self.at(pointer);
            let index = current
                .and_then(|f| {
                    self.frames
                        .iter()
                        .position(|w| w.window.handle == f.window.handle)
                })
                .map_or(0, |i| (i + 1) % self.frames.len());
            self.keyboard = Some(self.frames[index].window.handle);
        }
        let before = self.at(pointer).map(|w| w.window.handle);
        if let Some(owner) = self.owner
            && (click || accept || self.refreshed.elapsed() >= REFRESH)
        {
            if win::desktop_bounds() != (self.origin, self.size) {
                return Err(tr("recorder-window-display"));
            }
            self.frames = win::window_frames(owner);
            self.refreshed = Instant::now();
        }
        if self.owner.is_some() {
            ctx.request_repaint_after(REFRESH);
        }
        let target = self.at(pointer);
        // A disappearing foreground window must never select the one behind it.
        if (click || accept)
            && let Some(frame) = target
            && Some(frame.window.handle) == before
        {
            return Ok(Some(frame.window.clone()));
        }
        let painter = ui.painter_at(area);
        let dim = Color32::from_black_alpha(104);
        let title = if let Some(frame) = target {
            let rect = local(bounds(frame.origin, frame.size)).intersect(area);
            ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
            let (top, rest) = area.split_top_bottom_at_y(rect.top());
            let (middle, bottom) = rest.split_top_bottom_at_y(rect.bottom());
            let (left, _) = middle.split_left_right_at_x(rect.left());
            let (_, right) = middle.split_left_right_at_x(rect.right());
            for part in [top, bottom, left, right] {
                painter.rect_filled(part, 0, dim);
            }
            painter.rect_stroke(
                rect,
                0,
                Stroke::new(4.0, brand::ACCENT_HOVER),
                StrokeKind::Inside,
            );
            painter.rect_stroke(
                rect.shrink(4.0),
                0,
                Stroke::new(1.0, Color32::WHITE),
                StrokeKind::Inside,
            );
            frame.window.title.clone()
        } else {
            painter.rect_filled(area, 0, dim);
            tr("recorder-pick-window")
        };
        let screen = self
            .screens
            .iter()
            .find(|r| pointer.is_some_and(|p| r.contains(p)))
            .or_else(|| self.screens.first())
            .copied()
            .unwrap_or(desktop);
        let anchor = pointer.unwrap_or(screen.center());
        let hint = tr("recorder-window-hint");
        let response = ui.interact(area, egui::Id::new("pick_window"), egui::Sense::hover());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Label, true, format!("{title} · {hint}"))
        });
        badge(
            &painter,
            local(screen),
            area.min + (anchor - desktop.min) / scale,
            title,
            hint,
        );
        Ok(None)
    }
}

/// Paint only: the label can never intercept a click aimed at the desktop.
fn badge(painter: &egui::Painter, screen: Rect, pointer: Pos2, title: String, hint: String) {
    let width = (screen.width() - 48.0).clamp(100.0, 480.0);
    let mut job =
        egui::text::LayoutJob::simple(title, FontId::proportional(16.0), Color32::WHITE, width);
    job.wrap.max_rows = 1;
    let title = painter.layout_job(job);
    let hint = painter.layout(
        hint,
        FontId::proportional(13.0),
        Color32::from_gray(216),
        width,
    );
    let size = vec2(
        title.size().x.max(hint.size().x) + 28.0,
        title.size().y + hint.size().y + 22.0,
    );
    let mut pos = pointer + vec2(18.0, 24.0);
    pos.x = pos
        .x
        .min(screen.right() - size.x - 8.0)
        .max(screen.left() + 8.0);
    if pos.y + size.y > screen.bottom() - 8.0 {
        pos.y = pointer.y - size.y - 16.0;
    }
    let rect = Rect::from_min_size(pos, size);
    painter.rect_filled(rect, 8, Color32::from_rgb(27, 28, 34));
    painter.rect_stroke(
        rect,
        8,
        Stroke::new(1.0, brand::ACCENT_HOVER),
        StrokeKind::Inside,
    );
    let text = pos + vec2(14.0, 9.0);
    painter.galley(text + vec2(0.0, title.size().y + 4.0), hint, Color32::WHITE);
    painter.galley(text, title, Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaled_pointer_uses_the_frontmost_frame_and_exclusive_right_edge_on_a_left_display() {
        let frame = |handle, x| WindowFrame {
            window: WindowInfo {
                handle,
                title: "Same title".into(),
                process: "fixture.exe".into(),
            },
            origin: [x, 180],
            size: [600, 450],
        };
        let ctx = Context::default();
        let mut picker = Picker::new(
            &ctx,
            Some(1),
            Some(vec![frame(1, -1400), frame(2, -1400), frame(3, -1200)]),
        )
        .unwrap();
        picker.origin = [-1500, 0];
        picker.size = [3000, 900];
        let mut pick = |x| {
            let pos = pos2(x, 210.0);
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(2000.0, 600.0))),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(1.5);
            input.events.push(egui::Event::PointerMoved(pos));
            for pressed in [true, false] {
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let mut selected = None;
            let mut output = ctx.run_ui(input, |ui| {
                selected = picker.show(ui).unwrap().map(|w| w.handle);
            });
            output.textures_delta.clear();
            selected
        };
        assert_eq!(pick(300.0), Some(2));
        assert_eq!(pick(700.0 / 1.5), Some(3));
        assert_eq!(pick(850.0), None);
    }
}
