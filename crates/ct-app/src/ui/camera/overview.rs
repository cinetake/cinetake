//! The overview bypasses this timeline's camera, while preserving nested cameras.
use super::*;
use ct_engine::composition::{SceneOptions, build_scene_with_options, scale_scene};
use egui::{Color32, Pos2, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

#[derive(Clone, Copy)]
pub(super) struct Drag {
    start: Pos2,
    base: CameraView,
    resize: bool,
    time: Time,
}

fn fitted_size(available: f32, canvas: [u32; 2]) -> egui::Vec2 {
    let aspect = canvas[0].max(1) as f32 / canvas[1].max(1) as f32;
    let width = available.max(1.0).min(220.0 * aspect);
    vec2(width, width / aspect)
}

pub(super) fn show(ui: &mut Ui, app: &mut EditorApp) {
    let canvas = app.canvas_size();
    let size = fitted_size(ui.available_width(), canvas);
    let (width, height) = (size.x, size.y);
    let (area, response) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            !app.is_focused_scope_locked(),
            tr("camera-overview"),
        )
    });
    let time = app.state.playhead;
    let view = app.project().timeline.camera.as_ref().unwrap().at(time);
    let target = [
        (width * ui.ctx().pixels_per_point()).round().max(16.0) as u32,
        (height * ui.ctx().pixels_per_point()).round().max(16.0) as u32,
    ];
    if let Some(renderer) = &app.canvas_renderer {
        app.state.camera.overview_cache.set_max_texture_dimension(
            renderer
                .gpu_context()
                .device
                .limits()
                .max_texture_dimension_2d,
        );
    }
    let shown = app.shown_time();
    app.sync_composition_levels();
    let project = app.doc.project();
    let player = &mut app.player;
    let playing = player.is_playing();
    let cache = &mut app.state.camera.overview_cache;
    let (scene, _) = app
        .composition_levels
        .draw(ui.ctx(), project, None, playing, |audio_frame| {
            build_scene_with_options(
                project,
                shown,
                target[0] as f32 / canvas[0].max(1) as f32,
                cache,
                |id| player.frame(id),
                SceneOptions {
                    bypass_current_camera: true,
                    audio_frame,
                    ..Default::default()
                },
            )
        });
    let painter = ui.painter_at(area);
    painter.rect_filled(area, 0, Color32::BLACK);
    if let Some(error) = cache.sample_error() {
        ui.colored_label(
            ui.visuals().error_fg_color,
            tr(crate::ui::scene_sample_error::key(error)),
        );
        // An incomplete picture cannot authorize invisible camera-handle edits.
        // Keep an existing gesture owned while held, then settle only its release.
        if response.drag_stopped() && app.state.camera.drag.take().is_some() {
            app.finish_live_edit();
        }
        return;
    }
    if app.state.camera.renderer.is_none() {
        app.state.camera.renderer = app
            .canvas_renderer
            .as_ref()
            .map(crate::canvas_render::CanvasRenderer::fork);
    }
    if let Some(renderer) = &mut app.state.camera.renderer {
        let texture = renderer.render(&scale_scene(scene, target));
        painter.image(
            texture,
            area,
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    let center = area.min
        + vec2(
            view.center[0] * area.width(),
            view.center[1] * area.height(),
        );
    let frame = Rect::from_center_size(center, area.size() * view.extent);
    painter.rect_stroke(
        frame.shrink(1.0),
        0,
        Stroke::new(2.0, crate::theme::brand::ACCENT_HOVER),
        StrokeKind::Inside,
    );
    let corner = frame.max - vec2(4.0, 4.0);
    painter.rect_filled(
        Rect::from_center_size(corner, vec2(8.0, 8.0)),
        1,
        Color32::WHITE,
    );
    if response.drag_started()
        && !app.is_focused_scope_locked()
        && let Some(start) = ui.input(|input| input.pointer.press_origin())
    {
        app.finish_live_edit();
        app.player.pause();
        app.state.camera.drag = Some(Drag {
            start,
            base: view,
            resize: start.distance(corner) <= 14.0,
            time,
        });
    }
    if response.dragged()
        && let Some(drag) = app.state.camera.drag
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let mut changed = drag.base;
        if drag.resize {
            // Preserve the grab offset inside the handle. The dominant normalized
            // axis gives one uniform extent, including a purely horizontal drag.
            let delta = (pointer - drag.start) / area.size();
            let change = if delta.x.abs() >= delta.y.abs() {
                delta.x
            } else {
                delta.y
            };
            changed.extent = drag.base.extent + 2.0 * change;
        } else {
            changed.center[0] += (pointer.x - drag.start.x) / area.width();
            changed.center[1] += (pointer.y - drag.start.y) / area.height();
        }
        set_view(app, response.id, drag.time, changed);
    }
    if response.drag_stopped() {
        app.state.camera.drag = None;
        app.finish_live_edit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overview_fits_portrait_and_extreme_valid_canvas_sizes_without_losing_aspect() {
        for canvas in [[1920, 1080], [1080, 1920], [16, 8192], [8192, 16]] {
            let size = fitted_size(290.0, canvas);
            assert!(size.x <= 290.0 && size.y <= 220.0);
            assert!((size.x / size.y - canvas[0] as f32 / canvas[1] as f32).abs() < 0.001);
        }
    }
}
