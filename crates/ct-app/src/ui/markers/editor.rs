use super::*;
use crate::ui::direction::ShowMirrored as _;
use crate::ui::widgets::accessible_name;
use egui::{DragValue, TextEdit};

pub fn show(ui: &mut Ui, app: &mut EditorApp) {
    if !app.state.markers.open {
        return;
    }
    let mut open = true;
    egui::Window::new(tr("marker-edit-title"))
        .id(Id::new("marker_editor"))
        .open(&mut open)
        .default_width(420.0)
        .resizable(true)
        .show_mirrored(ui.ctx(), |ui| {
            ui.label(tr("marker-clock-hint"));
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !app.is_focused_scope_locked(),
                        egui::Button::new(tr("action-add-marker")),
                    )
                    .clicked()
                {
                    let time = app.state.playhead;
                    if let Some(id) = app.edit(&tr("action-add-marker"), |p| {
                        Ok(p.timeline.add_marker(time, ""))
                    }) {
                        open_timeline(app, id);
                    }
                }
                if ui
                    .add_enabled(can_add_clip(app), egui::Button::new(tr("marker-add-clip")))
                    .clicked()
                {
                    add_clip(app);
                }
                let copy = commands::Command::CopyChapters;
                if ui
                    .add_enabled(copy.enabled(app), egui::Button::new(copy.label()))
                    .on_hover_text(tr("marker-copy-chapters-hint"))
                    .on_disabled_hover_text(tr("marker-copy-chapters-hint"))
                    .clicked()
                {
                    copy.execute(app);
                }
            });
            list::show(ui, app);
            ui.separator();
            if let Some(address) = app.state.markers.selected.clone() {
                edit_selected(ui, app, &address);
            }
        });
    if !open {
        commands::Command::Close.execute(app);
    }
}

fn edit_selected(ui: &mut Ui, app: &mut EditorApp, address: &MarkerAddress) {
    let Some(marker) = stored(app, address) else {
        return;
    };
    let (mut label, time, min, max, frozen) = match marker {
        StoredMarker::Clip(clip, marker) => (
            marker.label.clone(),
            marker.source_time,
            if clip.source_len.is_none() {
                clip.source_in.min(marker.source_time).min(Time::ZERO)
            } else {
                Time::ZERO
            },
            clip.source_len.map(|t| t - Time(1)),
            clip.is_still(),
        ),
        StoredMarker::Timeline(marker) => {
            (marker.label.clone(), marker.time, Time::ZERO, None, false)
        }
    };
    let enabled = editable(app, address);
    ui.add_enabled_ui(enabled, |ui| {
        ui.label(tr("marker-label"));
        let response = ui.add(TextEdit::singleline(&mut label).desired_width(f32::INFINITY));
        accessible_name(&response, &tr("marker-label"));
        if ui.is_rect_visible(response.rect) && app.fonts.needs_cjk_for_text(&label) {
            app.fonts
                .ensure_cjk(ui.ctx(), app.settings.effective_language());
        }
        if response.changed() {
            change(app, address, time, label.clone(), response.id);
        }
        if response.lost_focus() {
            app.finish_live_edit();
        }
        let mut seconds = time.as_seconds();
        let name = tr(if address.clip.is_some() {
            "marker-source-time"
        } else {
            "marker-timeline-time"
        });
        let response = ui
            .horizontal(|ui| {
                ui.label(&name);
                ui.add_enabled(
                    !frozen,
                    DragValue::new(&mut seconds)
                        .speed(0.01)
                        .range(min.as_seconds()..=max.map_or(86_400.0, Time::as_seconds))
                        .clamp_existing_to_range(false)
                        .suffix(tr("marker-seconds-suffix")),
                )
            })
            .inner;
        accessible_name(&response, &name);
        if response.changed() {
            change(
                app,
                address,
                Time::from_seconds(seconds),
                label,
                response.id,
            );
        }
        if response.drag_stopped() || response.lost_focus() {
            app.finish_live_edit();
        }
        if frozen {
            ui.label(tr("marker-frozen-hint"));
        }
        if ui.button(tr("marker-remove")).clicked() {
            remove(app, address.clone());
        }
    });
}
