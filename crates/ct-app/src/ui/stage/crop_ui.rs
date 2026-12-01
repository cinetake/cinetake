//! Crop handles edit the same fractions used by the properties panel and renderer.
use super::{
    crop::{self, CropDrag, Grab, Mapping},
    editable_clip,
    view::View,
};
use crate::{app::EditorApp, theme::brand, ui::widgets::accessible_name};
use ct_model::{ClipId, ClipSource, Time};
use egui::{Color32, FontId, Rect, Sense, Stroke, StrokeKind, Ui, vec2};

pub(super) fn selected(app: &EditorApp) -> Option<ClipId> {
    let [id] = app.state.selection.as_slice() else {
        return None;
    };
    (editable_clip(app, *id)
        && app
            .project()
            .timeline
            .clip(*id)
            .is_some_and(|clip| !matches!(clip.source, ClipSource::Annotation(_))))
    .then_some(*id)
}

pub(super) fn show(
    ui: &mut Ui,
    app: &mut EditorApp,
    response: &egui::Response,
    view: View,
    time: Time,
) {
    let selected =
        selected(app).filter(|id| app.project().timeline.clip(*id).unwrap().contains(time));
    let hint = if selected.is_some() {
        "canvas-crop-hint"
    } else if app.state.selection.iter().any(|id| {
        app.project()
            .timeline
            .clip(*id)
            .is_some_and(|c| matches!(c.source, ClipSource::Annotation(_)))
    }) {
        "canvas-crop-annotation"
    } else {
        "canvas-crop-select"
    };
    let painter = ui.painter_at(response.rect);
    let text = painter.layout(
        ct_i18n::tr(hint),
        FontId::proportional(13.0),
        Color32::WHITE,
        (response.rect.width() - 24.0).max(1.0),
    );
    painter.galley(
        response.rect.left_top() + vec2(12.0, 10.0),
        text,
        Color32::WHITE,
    );
    if let Some(id) = selected {
        handles(ui, app, id, view, time);
    } else if app.state.canvas.crop_drag.take().is_some() {
        app.finish_live_edit();
    }
    if response.clicked()
        && app.state.canvas.crop_drag.is_none()
        && let Some(pointer) = response.interact_pointer_pos()
    {
        app.set_selection(
            ct_engine::composition::hit_test(app.project(), time, view.to_canvas(pointer))
                .into_iter()
                .collect(),
        );
    }
}

fn handles(ui: &mut Ui, app: &mut EditorApp, id: ClipId, view: View, time: Time) {
    let clip = app.project().timeline.clip(id).unwrap().clone();
    let local = time - clip.start;
    let sampled_crop = clip.transform.crop.at(local);
    let index = app.project().timeline.find(id).unwrap().track;
    let Some(placement) = ct_engine::composition::placement(app.project(), &clip, index, time)
    else {
        return;
    };
    let warp = clip.transform.corner_pin.as_ref().and_then(|pin| {
        ct_engine::composition::corner_warp(placement.full_transform, pin.at(time - clip.start))
    });
    let mapping = Mapping {
        full: placement.full_transform,
        warp,
        view,
        camera: ct_engine::camera::for_track(app.project(), index, time),
    };
    if mapping.picture(mapping.view.rect.center()).is_none() {
        return;
    }
    let painter = ui.painter();
    for (crop, color) in [
        ([0.0; 4], Color32::from_white_alpha(100)),
        (sampled_crop, brand::ACCENT_HOVER),
    ] {
        let points: Option<Vec<_>> = (0..5)
            .map(|i| mapping.screen(crop::point(crop, Grab::Corner(i % 4))))
            .collect();
        if let Some(points) = points {
            painter.add(egui::Shape::line(points, Stroke::new(1.5, color)));
        }
    }
    for (index, grab) in crop::HANDLES.into_iter().enumerate() {
        let Some(point) = mapping.screen(crop::point(sampled_crop, grab)) else {
            continue;
        };
        let active = app
            .state
            .canvas
            .crop_drag
            .is_some_and(|drag| drag.clip == id && drag.grab == grab);
        if !ui.clip_rect().contains(point) && !active {
            continue;
        }
        let rect = Rect::from_center_size(point, vec2(11.0, 11.0));
        ui.painter().rect_filled(rect, 1, Color32::WHITE);
        ui.painter().rect_stroke(
            rect,
            1,
            Stroke::new(1.5, brand::ACCENT_HOVER),
            StrokeKind::Inside,
        );
        let response = ui.interact(
            rect.expand(3.0),
            ui.id().with(("crop-handle", id, index)),
            Sense::click_and_drag(),
        );
        let label = ct_i18n::tr(
            [
                "canvas-crop-top-left",
                "canvas-crop-top",
                "canvas-crop-top-right",
                "canvas-crop-right",
                "canvas-crop-bottom-right",
                "canvas-crop-bottom",
                "canvas-crop-bottom-left",
                "canvas-crop-left",
            ][index],
        );
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
        accessible_name(&response, &label);
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        if response.drag_started()
            && let Some(start) = ui
                .input(|i| i.pointer.press_origin())
                .and_then(|p| mapping.picture(p))
        {
            app.finish_live_edit();
            app.player.pause();
            app.state.canvas.crop_drag = Some(CropDrag {
                clip: id,
                mapping,
                base: sampled_crop,
                local,
                grab,
                start,
            });
        }
        if response.dragged()
            && let Some(drag) = app
                .state
                .canvas
                .crop_drag
                .filter(|d| d.clip == id && d.grab == grab)
            && let Some(point) = response
                .interact_pointer_pos()
                .and_then(|p| drag.mapping.picture(p))
        {
            let value = crop::drag(
                drag.base,
                drag.grab,
                [point[0] - drag.start[0], point[1] - drag.start[1]],
            );
            app.edit_clip_live("Crop", id, |clip| {
                crate::ui::properties::crop::set_at(&mut clip.transform.crop, drag.local, value);
            });
        }
        if response.drag_stopped() {
            app.state.canvas.crop_drag = None;
            app.finish_live_edit();
        }
    }
}
