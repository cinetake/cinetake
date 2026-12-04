//! The shared GPU picture for editor and fullscreen composition views.
use crate::app::EditorApp;
use ct_engine::composition::{SceneOptions, build_scene_with_options, scale_scene};
use ct_i18n::tr;
use egui::{Align2, Color32, FontId, Pos2, Rect, Ui, pos2};

pub fn draw(ui: &mut Ui, app: &mut EditorApp, rect: Rect, viewport: Rect) {
    let canvas = app.canvas_size();
    let ppp = ui.ctx().pixels_per_point();
    let target = app.settings.performance.preview_quality.target([
        ((rect.width() * ppp).round() as u32).clamp(16, canvas[0].max(16) * 2),
        ((rect.height() * ppp).round() as u32).clamp(16, canvas[1].max(16) * 2),
    ]);
    app.player.set_max_frame_size(Some((target[0], target[1])));
    if let Some(renderer) = &app.canvas_renderer {
        let limit = renderer
            .gpu_context()
            .device
            .limits()
            .max_texture_dimension_2d;
        app.player.set_max_texture_dimension(limit);
        app.scene_cache.set_max_texture_dimension(limit);
    }
    let time = app.shown_time();
    app.sync_composition_levels();
    let masks = app.mask_analysis.masks();
    let project = app.doc.project();
    let player = &mut app.player;
    let playing = player.is_playing();
    let cache = &mut app.scene_cache;
    let (scene, levels) =
        app.composition_levels
            .draw(ui.ctx(), project, None, playing, |audio_frame| {
                build_scene_with_options(
                    project,
                    time,
                    target[0] as f32 / canvas[0].max(1) as f32,
                    cache,
                    |id| player.frame(id),
                    SceneOptions {
                        audio_frame,
                        background_masks: Some(&masks),
                        ..Default::default()
                    },
                )
            });
    // A clip without its mask is shown with its background, and says so.
    let unmasked = masks.take_unavailable().is_some();
    masks.finish_frame();
    let painter = ui.painter_at(viewport.intersect(ui.clip_rect()));
    if let Some(error) = cache.sample_error() {
        // The source scene is incomplete; never present it as a valid picture.
        painter.rect_filled(rect, 0, Color32::BLACK);
        let area = Rect::from_min_size(
            rect.min + egui::vec2(8.0, 8.0),
            egui::vec2((rect.width() - 16.0).max(80.0), 72.0),
        );
        let mut status = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("lottie-group-sample-status")
                .max_rect(area),
        );
        egui::Frame::popup(&ui.ctx().global_style()).show(&mut status, |ui| {
            ui.colored_label(
                ui.visuals().error_fg_color,
                tr(crate::ui::scene_sample_error::key(error)),
            );
        });
        return;
    }
    match app.canvas_renderer.as_mut() {
        Some(renderer) => {
            let texture = renderer.render(&scale_scene(scene, target));
            painter.image(
                texture,
                rect,
                Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            if let Some(error) = renderer.custom_color_error() {
                let area = Rect::from_min_size(
                    rect.min + egui::vec2(8.0, 8.0),
                    egui::vec2((rect.width() - 16.0).max(80.0), 72.0),
                );
                let mut status = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt("custom-color-status")
                        .max_rect(area),
                );
                egui::Frame::popup(&ui.ctx().global_style()).show(&mut status, |ui| {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                });
            }
        }
        None => {
            painter.rect_filled(rect, 0, Color32::BLACK);
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                tr("canvas-no-gpu"),
                FontId::proportional(13.0),
                Color32::GRAY,
            );
        }
    }
    if levels.label_id().is_some() {
        let area = Rect::from_min_size(
            rect.min + egui::vec2(8.0, 8.0),
            egui::vec2((rect.width() - 16.0).max(80.0), 72.0),
        );
        let mut status = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("audio-level-status")
                .max_rect(area),
        );
        egui::Frame::popup(&ui.ctx().global_style()).show(&mut status, |ui| {
            crate::composition_levels::show_status(ui, app, &levels);
        });
    }
    if unmasked {
        let text = match app.mask_analysis.progress() {
            Some((fraction, _)) => ct_i18n::tr!(
                "bgr-preview-analysing",
                percent = (fraction * 100.0).round() as i64
            ),
            None => tr("bgr-preview-missing"),
        };
        let area = Rect::from_min_size(
            rect.left_bottom() + egui::vec2(8.0, -44.0),
            egui::vec2((rect.width() - 16.0).max(80.0), 36.0),
        );
        let mut status = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("background-mask-status")
                .max_rect(area),
        );
        egui::Frame::popup(&ui.ctx().global_style()).show(&mut status, |ui| {
            ui.label(text);
        });
    }
}
