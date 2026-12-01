//! Central canvas (composition preview) with its mode/zoom bar and transport controls.

use crate::ui::widgets::ComboBoxExt as _;
use ct_i18n::tr;
use ct_model::{ClipId, Time};
use egui::{
    Align, Align2, CentralPanel, Color32, FontId, Frame, Layout, Margin, Panel, Rect, RichText,
    Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use egui_phosphor::regular as icon;

use crate::actions::Action;
use crate::app::EditorApp;
use crate::theme::{Palette, brand};
use crate::ui::widgets::{accessible_name, accessible_toggle, action_icon_button};

pub mod commands;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CanvasZoom {
    #[default]
    Fit,
    Percent(u32),
}

impl CanvasZoom {
    pub const PRESETS: [CanvasZoom; 7] = [
        CanvasZoom::Fit,
        CanvasZoom::Percent(25),
        CanvasZoom::Percent(50),
        CanvasZoom::Percent(75),
        CanvasZoom::Percent(100),
        CanvasZoom::Percent(150),
        CanvasZoom::Percent(200),
    ];

    pub fn label(self) -> String {
        match self {
            CanvasZoom::Fit => tr("canvas-zoom-fit"),
            CanvasZoom::Percent(p) => format!("{p} %"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CanvasMode {
    #[default]
    Select,
    Pan,
    Crop,
}

#[derive(Debug)]
pub struct CanvasState {
    pub zoom: CanvasZoom,
    pub mode: CanvasMode,
    /// Workspace offset in composition pixels; never part of the saved project.
    pub pan: [f32; 2],
    pub pan_drag: Option<crate::ui::stage::view::PanDrag>,
    pub crop_drag: Option<crate::ui::stage::crop::CropDrag>,
    pub safe_areas: bool,
    pub snap_guides: bool,
    pub guides: [Option<f32>; 2],
    pub motion_edit: Option<crate::ui::motion_canvas::MotionEdit>,
    pub cursor_edit: Option<crate::ui::cursor_edit::CursorEdit>,
    /// Interaction with the selected clip on the canvas.
    pub drag: Option<crate::ui::stage::StageDrag>,
    /// Clip whose freeze region is edited on the canvas: its handles replace the
    /// clip's own while it is the only selected clip (see [`crate::ui::picture_region`]).
    pub region_edit: Option<ClipId>,
    /// Whether the last frame drew the edited freeze region on the canvas (not while
    /// its clip is off the playhead or a media preview stands in for the canvas). Esc
    /// then ends the editing before it deselects.
    pub region_shown: bool,
    /// Screen rectangle of the canvas in the last frame.
    pub last_view: egui::Rect,
}

impl Default for CanvasState {
    fn default() -> Self {
        Self {
            zoom: CanvasZoom::default(),
            mode: CanvasMode::default(),
            pan: [0.0; 2],
            pan_drag: None,
            crop_drag: None,
            safe_areas: false,
            snap_guides: true,
            guides: [None; 2],
            motion_edit: None,
            cursor_edit: None,
            drag: None,
            region_edit: None,
            region_shown: false,
            last_view: egui::Rect::NOTHING,
        }
    }
}

/// Finishes the current gesture before changing which editor owns the canvas.
pub fn set_mode(app: &mut EditorApp, mode: CanvasMode) {
    app.finish_live_edit();
    let state = &mut app.state.canvas;
    state.drag = None;
    state.crop_drag = None;
    state.pan_drag = None;
    state.guides = [None; 2];
    state.region_edit = None;
    state.motion_edit = None;
    state.cursor_edit = None;
    state.mode = mode;
}

/// Rectangle of the composition inside `area`, centred, keeping the aspect ratio.
///
/// `scale` is the canvas zoom (1.0 = one composition pixel per screen point);
/// `None` fits the composition into the area.
pub fn canvas_rect(area: Rect, size: [u32; 2], scale: Option<f32>) -> Rect {
    let w = size[0].max(1) as f32;
    let h = size[1].max(1) as f32;
    let scale = scale.unwrap_or_else(|| (area.width() / w).min(area.height() / h).max(0.0));
    Rect::from_center_size(area.center(), vec2(w * scale, h * scale))
}

pub fn show(ui: &mut Ui, app: &mut EditorApp) {
    let palette = Palette::of(ui);
    crate::ui::picture_region::sync(app);
    // The stage records whether it draws the edited freeze region; a media preview
    // takes its place.
    app.state.canvas.region_shown = false;
    CentralPanel::default()
        .frame(Frame::new().fill(palette.backdrop))
        .show(ui, |ui| {
            canvas_bar(ui, app, &palette);
            transport(ui, app, &palette);
            if app.preview.is_some() {
                preview_area(ui, app, &palette);
            } else {
                canvas_area(ui, app, &palette);
            }
        });
}

fn canvas_bar(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    Panel::top("canvas_bar")
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::symmetric(8, 4)),
        )
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if let Some(preview) = &app.preview {
                    let title = ct_i18n::tr!("canvas-preview-title", name = preview.name.clone());
                    ui.label(
                        RichText::new(icon::PLAY_CIRCLE)
                            .size(16.0)
                            .color(brand::ACCENT_HOVER),
                    );
                    ui.label(RichText::new(title).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        action_icon_button(ui, app, Action::FullscreenPreview);
                        if crate::ui::widgets::icon_button(
                            ui,
                            icon::X,
                            &tr("media-close-preview"),
                            true,
                        )
                        .clicked()
                        {
                            commands::Command::ClosePreview.execute(app, ui.ctx());
                        }
                    });
                    return;
                }
                let modes = [
                    (CanvasMode::Select, icon::CURSOR, "canvas-mode-select"),
                    (CanvasMode::Pan, icon::HAND, "canvas-mode-pan"),
                    (CanvasMode::Crop, icon::CROP, "canvas-mode-crop"),
                ];
                for (mode, glyph, label) in modes {
                    let selected = app.state.canvas.mode == mode;
                    let response = ui.selectable_label(selected, RichText::new(glyph).size(16.0));
                    accessible_toggle(&response, &tr(label), selected);
                    if response.on_hover_text(tr(label)).clicked() {
                        commands::Command::Mode(mode).execute(app, ui.ctx());
                    }
                }
                ui.separator();
                let zoom = egui::ComboBox::from_id_salt("canvas_zoom")
                    .width(84.0)
                    .selected_text(app.state.canvas.zoom.label())
                    .show_choices(ui, |ui| {
                        for zoom in CanvasZoom::PRESETS {
                            if ui
                                .selectable_label(app.state.canvas.zoom == zoom, zoom.label())
                                .clicked()
                            {
                                commands::Command::Zoom(zoom).execute(app, ui.ctx());
                            }
                        }
                    });
                accessible_name(&zoom.response, &tr("canvas-zoom"));
                action_icon_button(ui, app, Action::FullscreenPreview);
                if app.state.canvas.mode == CanvasMode::Crop
                    && ui
                        .add_enabled(
                            commands::Command::ResetCrop.enabled(app),
                            egui::Button::new(tr("canvas-crop-reset")),
                        )
                        .clicked()
                {
                    commands::Command::ResetCrop.execute(app, ui.ctx());
                }
                for (command, value, glyph, key) in [
                    (
                        commands::Command::ToggleSafeAreas,
                        app.state.canvas.safe_areas,
                        icon::FRAME_CORNERS,
                        "canvas-safe-areas",
                    ),
                    (
                        commands::Command::ToggleSnapGuides,
                        app.state.canvas.snap_guides,
                        icon::MAGNET,
                        "canvas-snap-guides",
                    ),
                ] {
                    let response = ui.selectable_label(value, RichText::new(glyph).size(16.0));
                    accessible_toggle(&response, &tr(key), value);
                    if response.on_hover_text(tr(key)).clicked() {
                        command.execute(app, ui.ctx());
                    }
                }
                ui.label(
                    RichText::new(format!(
                        "{} × {} · {} fps",
                        app.canvas_size()[0],
                        app.canvas_size()[1],
                        app.frame_rate().label()
                    ))
                    .color(palette.text_weak)
                    .small(),
                );
            });
        });
}

pub(super) fn transport(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    Panel::bottom("transport")
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::symmetric(10, 7)),
        )
        .show(ui, |ui| {
            if app.preview.is_some() {
                seek_bar(ui, app);
            }
            let (position, duration, rate, playing) = match &app.preview {
                Some(p) => (
                    p.player().position(),
                    p.player().duration(),
                    p.frame_rate,
                    p.player().is_playing(),
                ),
                None => (
                    app.state.playhead,
                    app.timeline_end(),
                    app.frame_rate(),
                    app.player.is_playing(),
                ),
            };
            let timecode = RichText::new(format!(
                "{} / {}",
                position.timecode(rate),
                duration.timecode(rate)
            ))
            .monospace()
            .color(palette.text);
            // Side panels can leave a narrow canvas. Keep every transport control
            // reachable instead of letting the timecode push them under Properties.
            let stacked = ui.available_width() < 420.0;
            if stacked {
                ui.vertical_centered(|ui| {
                    ui.label(timecode.clone());
                });
            }
            ui.horizontal(|ui| {
                let label_width = if stacked {
                    0.0
                } else {
                    ui.label(timecode).rect.width() + ui.spacing().item_spacing.x
                };
                // Centre the transport buttons in the remaining width.
                let buttons_width = 5.0 * 28.0 + 36.0 + 5.0 * ui.spacing().item_spacing.x;
                let free = ui.available_width() - buttons_width;
                ui.add_space(((free - label_width) / 2.0).max(0.0));
                action_icon_button(ui, app, Action::GotoStart);
                action_icon_button(ui, app, Action::PrevFrame);
                let play = if playing { icon::PAUSE } else { icon::PLAY };
                let tooltip = crate::ui::widgets::action_tooltip(
                    ui,
                    Action::PlayPause,
                    &app.settings.shortcuts,
                );
                let response = ui.add_enabled(
                    app.is_enabled(Action::PlayPause),
                    egui::Button::new(RichText::new(play).size(18.0).color(palette.primary_text))
                        .fill(palette.primary)
                        .min_size(vec2(36.0, 34.0)),
                );
                accessible_name(&response, &tooltip);
                if response
                    .on_hover_text(&tooltip)
                    .on_disabled_hover_text(&tooltip)
                    .clicked()
                {
                    app.state.run(Action::PlayPause);
                }
                action_icon_button(ui, app, Action::NextFrame);
                action_icon_button(ui, app, Action::GotoEnd);
                if app.preview.is_none() {
                    let looping = app.state.timeline.loop_playback;
                    let tooltip = crate::ui::widgets::action_tooltip(
                        ui,
                        Action::LoopPlayback,
                        &app.settings.shortcuts,
                    );
                    let response =
                        ui.selectable_label(looping, RichText::new(icon::REPEAT).size(16.0));
                    accessible_toggle(&response, &tooltip, looping);
                    if response.on_hover_text(&tooltip).clicked() {
                        app.state.run(Action::LoopPlayback);
                    }
                }
            });
        });
}

/// Thin progress bar of the previewed media; click or drag to seek.
fn seek_bar(ui: &mut Ui, app: &mut EditorApp) {
    let Some(preview) = &mut app.preview else {
        return;
    };
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 14.0), Sense::click_and_drag());
    let duration = preview.player().duration();
    if (response.clicked() || response.dragged())
        && let Some(p) = response.interact_pointer_pos()
        && duration > Time::ZERO
    {
        let fraction = ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64;
        let t = Time::from_seconds(duration.as_seconds() * fraction);
        let t = preview.frame_rate.snap_floor(t);
        preview.player_mut().seek(t);
    }
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), 4.0));
    let painter = ui.painter();
    painter.rect_filled(track, 2, ui.visuals().widgets.inactive.bg_fill);
    let fraction = if duration > Time::ZERO {
        (preview.player().position().as_seconds() / duration.as_seconds()).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let filled = Rect::from_min_max(
        track.min,
        pos2(track.left() + track.width() * fraction, track.bottom()),
    );
    painter.rect_filled(filled, 2, brand::ACCENT);
    painter.circle_filled(
        pos2(filled.right(), track.center().y),
        5.0,
        brand::ACCENT_HOVER,
    );
}

fn preview_area(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    let area = ui.available_rect_before_wrap();
    let (area, response) = ui.allocate_exact_size(area.size(), Sense::click());
    let Some(preview) = &mut app.preview else {
        return;
    };
    if response.clicked() {
        preview.player_mut().toggle();
    }
    let painter = ui.painter_at(area);
    let inner = area.shrink(16.0);
    if let Some(texture) = preview.texture() {
        let size = texture.size_vec2();
        let rect = canvas_rect(inner, [size.x as u32, size.y as u32], None);
        painter.rect_filled(rect, 0, Color32::BLACK);
        painter.image(
            texture.id(),
            rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        let ppp = ui.ctx().pixels_per_point();
        let target = app
            .settings
            .performance
            .preview_quality
            .target([(inner.width() * ppp) as u32, (inner.height() * ppp) as u32]);
        preview.request_size(target[0], target[1]);
    } else if preview.player().has_video() {
        egui::Spinner::new().paint_at(ui, Rect::from_center_size(inner.center(), vec2(24.0, 24.0)));
    } else {
        // Audio only: large waveform with a playhead.
        let band = Rect::from_center_size(
            inner.center(),
            vec2(inner.width(), inner.height().min(220.0)),
        );
        painter.rect_filled(band, 8, palette.panel);
        if let Some(waveform) = &preview.waveform {
            crate::ui::media_bin::draw_waveform(
                &painter,
                band.shrink(12.0),
                waveform,
                brand::ACCENT_HOVER,
            );
        }
        let duration = preview.player().duration();
        if duration > Time::ZERO {
            let f = (preview.player().position().as_seconds() / duration.as_seconds()) as f32;
            let x = band.left() + 12.0 + (band.width() - 24.0) * f.clamp(0.0, 1.0);
            painter.vline(x, band.y_range(), Stroke::new(1.5, brand::PLAYHEAD));
        }
    }
    if let Some(err) = &preview.error {
        painter.text(
            inner.center_bottom() - vec2(0.0, 12.0),
            Align2::CENTER_BOTTOM,
            err,
            FontId::proportional(12.0),
            brand::RECORD,
        );
    }
}

fn canvas_area(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    crate::ui::stage::show(ui, app, palette);
}

/// Full-window hint while files are dragged over the window.
pub fn drop_overlay(ctx: &egui::Context) {
    let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
    if !hovering {
        return;
    }
    let screen = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("drop_overlay"),
    ));
    painter.rect_filled(screen, 0, Color32::from_black_alpha(160));
    painter.rect_stroke(
        screen.shrink(12.0),
        12,
        Stroke::new(2.0, brand::ACCENT),
        StrokeKind::Inside,
    );
    painter.text(
        screen.center() - vec2(0.0, 18.0),
        Align2::CENTER_CENTER,
        icon::DOWNLOAD_SIMPLE,
        FontId::proportional(42.0),
        Color32::WHITE,
    );
    painter.text(
        screen.center() + vec2(0.0, 24.0),
        Align2::CENTER_CENTER,
        tr("media-drop-hint"),
        FontId::proportional(18.0),
        Color32::WHITE,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    #[test]
    fn fit_keeps_aspect_and_centres() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 1000.0));
        let r = canvas_rect(area, [1920, 1080], None);
        assert!((r.width() - 1000.0).abs() < 0.01);
        assert!((r.height() - 562.5).abs() < 0.01);
        assert_eq!(r.center(), area.center());
    }

    #[test]
    fn vertical_canvas_fits_height() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 500.0));
        let r = canvas_rect(area, [1080, 1920], None);
        assert!((r.height() - 500.0).abs() < 0.01);
        assert!((r.width() - 281.25).abs() < 0.01);
    }

    #[test]
    fn explicit_scale() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 100.0));
        let r = canvas_rect(area, [1920, 1080], Some(0.5));
        assert_eq!(r.size(), vec2(960.0, 540.0));
    }
}
