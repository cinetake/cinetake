//! Clip flags use the same resolved source positions as snapping and chapters.

use super::*;
use crate::ui::markers;

pub(super) fn show(ui: &mut Ui, app: &mut EditorApp, geo: &Geo) {
    // Own only visible interaction metadata before callbacks can edit the project.
    let visible: Vec<_> = app
        .project()
        .timeline
        .resolved_marker_refs()
        .into_iter()
        .filter_map(|marker| {
            let owner = marker
                .address
                .path
                .first()
                .copied()
                .or(marker.address.clip)?;
            let at = app.project().timeline.find(owner)?;
            let row = geo.row(at.track);
            if !row.intersects(geo.tracks) {
                return None;
            }
            let x = app.state.timeline.x_of(marker.time, geo.tracks.left());
            let flag = Rect::from_min_size(pos2(x - 5.0, row.bottom() - 17.0), vec2(10.0, 11.0));
            geo.tracks
                .contains(flag.center())
                .then(|| (flag, marker.into_owned()))
        })
        .collect();
    for (flag, marker) in visible {
        let painter = ui.painter_at(geo.tracks);
        painter.add(egui::Shape::convex_polygon(
            vec![
                flag.left_top(),
                flag.right_top(),
                flag.right_bottom(),
                flag.center_bottom() - vec2(0.0, 3.0),
                flag.left_bottom(),
            ],
            colors::MARKER,
            Stroke::NONE,
        ));
        let name = format!(
            "{}: {}",
            tr("marker-scope-clip"),
            if marker.label.is_empty() {
                tr("marker-untitled")
            } else {
                marker.label.clone()
            }
        );
        let response = ui.interact(
            flag.expand(3.0),
            Id::new(("clip_marker", &marker.address)),
            Sense::click_and_drag(),
        );
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name));
        accessible_name(&response, &name);
        if response.clicked() {
            app.state.playhead = marker.time;
            markers::open_address(app, marker.address.clone());
        }
        let editable = markers::editable(app, &marker.address);
        if response.drag_started()
            && editable
            && markers::source_at(app.project(), &marker.address, marker.time).is_some()
        {
            app.finish_live_edit();
            app.state.markers.drag = Some(markers::Drag {
                address: marker.address.clone(),
                label: marker.label.clone(),
            });
        }
        response
            .on_hover_ui(|ui| {
                if crate::ui::widgets::content_tooltip(ui, &app.fonts, &name) {
                    app.fonts
                        .ensure_cjk(ui.ctx(), app.settings.effective_language());
                }
            })
            .context_menu(|ui| {
                if ui.button(tr("marker-edit-title")).clicked() {
                    markers::open_address(app, marker.address.clone());
                    ui.close();
                }
                if ui
                    .add_enabled(editable, egui::Button::new(tr("marker-remove")))
                    .clicked()
                {
                    markers::remove(app, marker.address.clone());
                    ui.close();
                }
            });
    }
    update(ui, app, geo);
}

fn update(ui: &Ui, app: &mut EditorApp, geo: &Geo) {
    let Some(drag) = &app.state.markers.drag else {
        return;
    };
    let (address, label) = (drag.address.clone(), drag.label.clone());
    if let Some(pointer) = ui.input(|i| i.pointer.interact_pos()) {
        let mut time = app
            .frame_rate()
            .snap_nearest(app.state.timeline.time_at(pointer.x, geo.tracks.left()));
        if app.state.timeline.snapping {
            let targets = ct_model::snap::snap_targets_except_marker(
                &app.project().timeline,
                &[],
                app.state.playhead,
                &address,
            );
            let threshold =
                Time::from_seconds(f64::from(SNAP_PX / app.state.timeline.pixels_per_second));
            time = snap(time, &targets, threshold).unwrap_or(time);
        }
        if let Some(source_time) = markers::source_at(app.project(), &address, time) {
            markers::change(
                app,
                &address,
                source_time,
                label,
                Id::new(("clip_marker_drag", &address)),
            );
        }
    }
    if !ui.input(|i| i.pointer.primary_down()) {
        app.state.markers.drag = None;
        app.finish_live_edit();
    }
}
