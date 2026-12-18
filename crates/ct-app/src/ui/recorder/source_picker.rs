//! A recording source and its audio setting are committed together on confirmation.
use super::{MonitorInfo, RecorderDialog, SourceKind, WindowInfo, icon, win};
use crate::theme::Palette;
use crate::ui::{
    direction::{self, ShowMirrored},
    widgets,
};
use ct_i18n::tr;
use egui::{
    Align2, Button, Color32, Context, FontId, Frame, Id, Modal, Rect, Response, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, WidgetInfo,
    WidgetType, pos2, vec2,
};

mod previews;

impl Tile {
    fn show(&self, ui: &mut Ui, size: egui::Vec2, window: bool, selected: bool) -> Response {
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        response
            .widget_info(|| WidgetInfo::selected(WidgetType::Button, true, selected, &self.title));
        if ui.is_rect_visible(rect) {
            let p = Palette::of(ui);
            let painter = ui.painter_at(rect);
            let hover = response.hovered() || response.has_focus();
            if selected || hover {
                painter.rect_filled(
                    rect,
                    7,
                    if selected {
                        p.tab_selected
                    } else {
                        p.tab_hover
                    },
                );
                painter.rect_stroke(
                    rect,
                    7,
                    Stroke::new(if selected { 2.0 } else { 1.0 }, p.accent),
                    StrokeKind::Inside,
                );
            }
            let mut picture = rect.shrink(8.0);
            picture.max.y -= 24.0;
            let symbol = if window {
                icon::APP_WINDOW
            } else {
                icon::MONITOR
            };
            if let Some(texture) = &self.image {
                let factor = (picture.size() / texture.size_vec2()).min_elem();
                let image_rect =
                    Rect::from_center_size(picture.center(), texture.size_vec2() * factor);
                egui::Image::new(texture)
                    .corner_radius(3)
                    .paint_at(ui, image_rect);
            } else {
                painter.rect_filled(picture, 4, p.backdrop);
                painter.text(
                    picture.center(),
                    Align2::CENTER_CENTER,
                    symbol,
                    FontId::proportional(32.0),
                    p.text_weak,
                );
            }
            let rtl = direction::is_rtl(ui.ctx());
            let y = rect.bottom() - 17.0;
            let icon_pos = pos2(
                if rtl {
                    picture.right() - 8.0
                } else {
                    picture.left() + 8.0
                },
                y,
            );
            if let Some(texture) = &self.icon {
                egui::Image::new(texture)
                    .paint_at(ui, Rect::from_center_size(icon_pos, vec2(16.0, 16.0)));
            } else {
                painter.text(
                    icon_pos,
                    Align2::CENTER_CENTER,
                    symbol,
                    FontId::proportional(16.0),
                    p.text,
                );
            }
            let mut text = egui::text::LayoutJob::simple_singleline(
                self.title.clone(),
                FontId::proportional(12.5),
                p.text,
            );
            text.wrap.max_width = (picture.width() - 22.0).max(1.0);
            text.wrap.max_rows = 1;
            let title = painter.layout_job(text);
            let x = if rtl {
                picture.right() - 22.0 - title.size().x
            } else {
                picture.left() + 22.0
            };
            painter.galley(pos2(x, y - title.size().y / 2.0), title, p.text);
            if selected {
                let check = rect.right_top() + vec2(-15.0, 15.0);
                painter.circle_filled(check, 10.0, p.primary);
                painter.text(
                    check,
                    Align2::CENTER_CENTER,
                    icon::CHECK,
                    FontId::proportional(15.0),
                    p.primary_text,
                );
            }
        }
        response.on_hover_text(format!("{}\n{}", self.title, self.detail))
    }
}

fn audio_switch(ui: &mut Ui, audio: &mut bool) {
    let p = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
    if response.clicked() {
        *audio = !*audio;
    }
    let label = tr("recorder-system-audio");
    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, *audio, &label));
    let painter = ui.painter();
    let border = if response.has_focus() || response.hovered() {
        p.accent
    } else {
        p.text_weak
    };
    painter.rect(
        rect,
        8,
        p.panel_raised,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let rtl = direction::is_rtl(ui.ctx());
    let (origin, align, end) = if rtl {
        (
            rect.right_center() - vec2(12.0, 0.0),
            Align2::RIGHT_CENTER,
            rect.left_center() + vec2(30.0, 0.0),
        )
    } else {
        (
            rect.left_center() + vec2(12.0, 0.0),
            Align2::LEFT_CENTER,
            rect.right_center() - vec2(30.0, 0.0),
        )
    };
    painter.text(
        origin,
        align,
        format!("{}  {label}", icon::SPEAKER_HIGH),
        FontId::proportional(13.0),
        p.text,
    );
    let track = Rect::from_center_size(end, vec2(32.0, 18.0));
    painter.rect_filled(
        track,
        9,
        if *audio {
            p.primary
        } else {
            Color32::from_gray(108)
        },
    );
    painter.circle_filled(
        end + vec2(if *audio != rtl { 7.0 } else { -7.0 }, 0.0),
        6.0,
        Color32::WHITE,
    );
}

pub(super) fn monitor_label(m: &MonitorInfo) -> String {
    format!(
        "{} {} · {} × {}",
        tr("source-display"),
        m.index,
        m.width,
        m.height
    )
}

pub(super) struct Picker {
    owner: Option<usize>,
    windows: Vec<WindowInfo>,
    monitors: Vec<MonitorInfo>,
    window_tab: bool,
    selected: Option<usize>,
    audio: bool,
    tiles: Vec<Tile>,
    worker: Option<previews::Worker>,
}

struct Tile {
    id: usize,
    title: String,
    detail: String,
    target: Option<win::Target>,
    image: Option<TextureHandle>,
    icon: Option<TextureHandle>,
}

impl Picker {
    pub fn new(ctx: &Context, dialog: &RecorderDialog, owner: Option<usize>) -> Self {
        let mut picker = Self {
            owner,
            windows: Vec::new(),
            monitors: Vec::new(),
            window_tab: dialog.kind == SourceKind::Window,
            selected: None,
            audio: dialog.system_audio,
            tiles: Vec::new(),
            worker: None,
        };
        picker.reload(ctx, dialog);
        picker
    }

    fn reload(&mut self, ctx: &Context, dialog: &RecorderDialog) {
        self.worker = None;
        self.tiles.clear();
        let native = self.owner.filter(|_| dialog.window_preview.is_none());
        if self.window_tab {
            self.windows = if let Some(owner) = native {
                win::window_frames(owner)
                    .into_iter()
                    .map(|frame| frame.window)
                    .collect()
            } else if let Some(frames) = &dialog.window_preview {
                frames.iter().map(|f| f.window.clone()).collect()
            } else {
                dialog.windows.clone()
            };
            self.windows.retain(|w| Some(w.handle) != self.owner);
            self.selected = dialog
                .window
                .filter(|id| self.windows.iter().any(|w| w.handle == *id));
            self.tiles.extend(self.windows.iter().map(|w| Tile {
                id: w.handle,
                title: w.title.clone(),
                detail: w.process.clone(),
                target: Some(win::Target::Window(w.handle)),
                image: None,
                icon: None,
            }));
        } else {
            self.monitors = if native.is_some() {
                win::monitors()
            } else {
                dialog.monitors.clone()
            };
            self.selected = dialog.monitor_info().and_then(|current| {
                self.monitors
                    .iter()
                    .find(|m| m.device == current.device)
                    .map(|m| m.index)
            });
            self.tiles.extend(self.monitors.iter().map(|m| Tile {
                id: m.index,
                title: monitor_label(m),
                detail: m.name.clone(),
                target: Some(win::Target::SelectedMonitor(m.geometry())),
                image: None,
                icon: None,
            }));
        }
        if native.is_some() && !self.tiles.is_empty() {
            self.worker = previews::Worker::spawn(ctx.clone());
        }
    }

    fn upload(&mut self, ctx: &Context) {
        let Some(worker) = &self.worker else { return };
        for preview in worker.results.try_iter() {
            if let Some(tile) = self.tiles.iter_mut().find(|t| t.id == preview.id) {
                let texture =
                    |image| ctx.load_texture("recording-source", image, TextureOptions::LINEAR);
                tile.image = preview.image.map(texture);
                tile.icon = preview.icon.map(texture);
            }
        }
    }

    /// Returns true while the source chooser still owns the setup modal.
    pub fn show(&mut self, ctx: &Context, dialog: &mut RecorderDialog) -> bool {
        self.upload(ctx);
        let mut accept = false;
        let mut cancel = false;
        let modal = Modal::new(Id::new("recording_source_picker")).show_mirrored(ctx, |ui| {
            let palette = Palette::of(ui);
            let width = (ctx.content_rect().width() - 52.0).clamp(280.0, 568.0);
            let height = (ctx.content_rect().height() - 238.0).clamp(110.0, 312.0);
            Frame::new().inner_margin(12).show(ui, |ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.heading(tr("recorder-source-title"));
                    ui.with_layout(direction::trailing(ui), |ui| {
                        if widgets::icon_button(
                            ui,
                            icon::ARROWS_CLOCKWISE,
                            &tr("recorder-source-refresh"),
                            true,
                        )
                        .clicked()
                        {
                            self.reload(ctx, dialog);
                        }
                    });
                });
                ui.add_space(6.0);
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    ui.horizontal(|ui| {
                        for (window_tab, label) in
                            [(true, "source-window"), (false, "recorder-full-screen")]
                        {
                            let active = self.window_tab == window_tab;
                            let tab = ui.add_sized(
                                [width / 2.0, 34.0],
                                Button::new(tr(label)).frame(false),
                            );
                            widgets::accessible_toggle(&tab, &tr(label), active);
                            if active || tab.hovered() {
                                let color = if active {
                                    palette.accent
                                } else {
                                    palette.text_weak
                                };
                                ui.painter().hline(
                                    tab.rect.x_range(),
                                    tab.rect.bottom() - 1.0,
                                    Stroke::new(2.0, color),
                                );
                            }
                            if tab.clicked() && !active {
                                self.window_tab = window_tab;
                                self.reload(ctx, dialog);
                            }
                        }
                    });
                    let fill = if ui.visuals().dark_mode {
                        Color32::from_rgb(44, 45, 50)
                    } else {
                        Color32::from_gray(240)
                    };
                    Frame::new()
                        .fill(fill)
                        .corner_radius(6)
                        .inner_margin(12)
                        .show(ui, |ui| {
                            ui.set_width(width - 24.0);
                            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                            self.grid(ui, height);
                            ui.separator();
                            audio_switch(ui, &mut self.audio);
                        });
                });
                ui.add_space(10.0);
                ui.with_layout(direction::trailing(ui), |ui| {
                    let button =
                        Button::new(RichText::new(tr("prefs-apply")).color(palette.primary_text))
                            .min_size(vec2(112.0, 34.0))
                            .fill(palette.primary)
                            .corner_radius(17);
                    accept = ui.add_enabled(self.selected.is_some(), button).clicked();
                    cancel = ui
                        .add_sized(
                            [102.0, 34.0],
                            Button::new(tr("dialog-cancel")).corner_radius(17),
                        )
                        .clicked();
                });
            });
        });
        if cancel || modal.should_close() {
            return false;
        }
        if accept && let Some(id) = self.selected {
            if self.window_tab {
                let Some(window) = self.windows.iter().find(|w| w.handle == id) else {
                    return true;
                };
                dialog.kind = SourceKind::Window;
                dialog.apply_window_selection(window.clone());
            } else {
                dialog.kind = SourceKind::Display;
                dialog.monitors = std::mem::take(&mut self.monitors);
                dialog.monitor = Some(id);
                dialog.window_error = None;
            }
            dialog.system_audio = self.audio;
            return false;
        }
        true
    }

    fn grid(&mut self, ui: &mut Ui, height: f32) {
        let columns = if self.window_tab { 3 } else { 2 };
        let columns = columns
            .min((ui.available_width() / 145.0).floor() as usize)
            .max(1);
        let row_height = if self.window_tab { 144.0 } else { 192.0 };
        ScrollArea::vertical()
            .id_salt(("sources", self.window_tab))
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.tiles.is_empty() {
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), height),
                        egui::Layout::centered_and_justified(egui::Direction::TopDown),
                        |ui| {
                            ui.label(tr("recorder-source-empty"));
                        },
                    );
                    return;
                }
                let width = (ui.available_width()
                    - 10.0
                    - (columns - 1) as f32 * ui.spacing().item_spacing.x)
                    / columns as f32;
                for row in self.tiles.chunks_mut(columns) {
                    ui.horizontal(|ui| {
                        for tile in row {
                            let button = tile.show(
                                ui,
                                vec2(width, row_height),
                                self.window_tab,
                                self.selected == Some(tile.id),
                            );
                            if button.clicked() {
                                self.selected = Some(tile.id);
                            }
                            if ui.is_rect_visible(button.rect)
                                && let Some(worker) = &self.worker
                                && let Some(target) = tile.target.take()
                            {
                                let _ = worker.requests.send((tile.id, target));
                            }
                        }
                    });
                }
            });
    }
}
