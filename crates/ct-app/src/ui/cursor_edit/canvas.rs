use super::*;
use egui::{Color32, Pos2, Rect, Sense, Stroke, vec2};

#[derive(Clone, Copy)]
struct Mapping {
    transform: ct_render::Affine2,
    warp: Option<ct_render::Projective2>,
    rect: Rect,
    scale: f32,
    camera: ct_engine::camera::CameraMap,
}

impl Mapping {
    fn screen(self, point: [f32; 2]) -> Pos2 {
        let p = self.transform.apply(point[0], point[1]);
        let p = self.warp.and_then(|warp| warp.apply(p)).unwrap_or(p);
        let p = self.camera.apply(p);
        self.rect.min + vec2(p[0], p[1]) * self.scale
    }
    fn picture(self, point: Pos2) -> Option<[f32; 2]> {
        let p = (point - self.rect.min) / self.scale;
        let p = self.camera.invert([p.x, p.y]);
        let p = self
            .warp
            .and_then(|warp| warp.inverse())
            .and_then(|inverse| inverse.apply(p))
            .unwrap_or(p);
        self.transform
            .invert(p)
            .map(|p| p.map(|v| v.clamp(0.0, 1.0)))
    }
}

pub fn overlay(ui: &mut Ui, app: &mut EditorApp, rect: Rect, scale: f32) -> bool {
    let Some(mut state) = app.state.canvas.cursor_edit else {
        return false;
    };
    if app.state.selection.as_slice() != [state.clip] {
        app.state.canvas.cursor_edit = None;
        return false;
    }
    let Some(clip) = app.project().timeline.clip(state.clip).cloned() else {
        return false;
    };
    let time = app.shown_time();
    if !clip.contains(time) {
        return true;
    }
    let index = app.project().timeline.find(clip.id).unwrap().track;
    let Some(placement) = ct_engine::composition::placement(app.project(), &clip, index, time)
    else {
        return true;
    };
    let warp = clip.transform.corner_pin.as_ref().and_then(|pin| {
        ct_engine::composition::corner_warp(placement.full_transform, pin.at(time - clip.start))
    });
    let Some(points) = points(app, &clip) else {
        return true;
    };
    let Some(raw) = original(app, &clip) else {
        return true;
    };
    let size = raw.size.map(|v| v.max(1) as f32);
    let mapping = Mapping {
        transform: placement.full_transform,
        warp,
        rect,
        scale,
        camera: ct_engine::camera::for_track(app.project(), index, time),
    };
    let screen = |point: &CursorSample| mapping.screen([point.x / size[0], point.y / size[1]]);
    // At most 256 handles around the selected source time keep long recordings
    // responsive. Every point remains reachable in the virtualized source list.
    let middle = points.partition_point(|p| p.t < state.selected);
    let first = middle.saturating_sub(128);
    let last = (first + 256).min(points.len());
    let visible = &points[first..last];
    let painter = ui.painter().with_clip_rect(rect);
    painter.add(egui::Shape::line(
        visible.iter().map(screen).collect(),
        Stroke::new(1.5, crate::theme::brand::ACCENT_HOVER),
    ));
    for point in visible {
        let at = screen(point);
        if !rect.contains(at) {
            continue;
        }
        painter.circle_filled(
            at,
            if point.t == state.selected { 5.0 } else { 3.5 },
            if point.t == state.selected {
                Color32::YELLOW
            } else {
                Color32::WHITE
            },
        );
        let response = ui.interact(
            Rect::from_center_size(at, vec2(12.0, 12.0)),
            ui.id().with(("cursor-handle", point.t.ticks())),
            Sense::click_and_drag(),
        );
        let name = ct_i18n::tr!(
            "cursor-point-handle",
            time = format!("{:.3}", point.t.as_seconds())
        );
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name));
        accessible_name(&response, &name);
        if response.clicked() || response.drag_started() {
            state.selected = point.t;
        }
        if response.drag_started() {
            app.finish_live_edit();
            app.player.pause();
        }
        if response.dragged()
            && let Some(p) = response
                .interact_pointer_pos()
                .and_then(|point| mapping.picture(point))
        {
            point_change(app, clip.id, point.t, Some(p), true);
        }
        if response.drag_stopped() {
            app.finish_live_edit();
        }
    }
    app.state.canvas.cursor_edit = Some(state);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canvas_drag_inverts_scale_rotation_crop_basis_and_perspective() {
        let transform = ct_render::Affine2::rect([300.0, 180.0], [500.0, 240.0], 37.0);
        let warp = ct_engine::composition::corner_warp(
            transform,
            [[0.1, 0.0], [0.9, 0.15], [1.0, 1.0], [0.0, 0.85]],
        );
        assert!(warp.is_some());
        let mapping = Mapping {
            camera: Default::default(),
            transform,
            warp,
            rect: Rect::from_min_size(egui::pos2(30.0, 50.0), vec2(800.0, 600.0)),
            scale: 1.25,
        };
        for point in [[0.1, 0.2], [0.5, 0.5], [0.8, 0.9]] {
            let roundtrip = mapping.picture(mapping.screen(point)).unwrap();
            for axis in 0..2 {
                assert!((roundtrip[axis] - point[axis]).abs() < 0.00001);
            }
        }
    }
}
