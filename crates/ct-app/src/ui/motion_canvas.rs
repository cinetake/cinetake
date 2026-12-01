//! Direct curve drawing, node editing and perspective handles on the canvas.

use super::widgets::accessible_name;
use crate::app::EditorApp;
use crate::theme::brand;
use ct_i18n::tr;
use ct_model::motion::{CornerPin, MotionPath};
use ct_model::{Clip, ClipId, EditError, Time};
use egui::{Color32, Pos2, Rect, Sense, Stroke, Ui, vec2};

pub mod commands;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionEdit {
    Draw(ClipId),
    Path(ClipId),
    Corners(ClipId),
}

pub fn begin_edit(app: &mut EditorApp, mode: MotionEdit) {
    let id = match mode {
        MotionEdit::Draw(id) | MotionEdit::Path(id) | MotionEdit::Corners(id) => id,
    };
    let Some(at) = app.project().timeline.find(id) else {
        return;
    };
    let track = &app.project().timeline.tracks[at.track];
    let clip = &track.clips[at.index];
    if app.is_focused_scope_locked()
        || track.locked
        || !clip.source.has_video()
        || (matches!(mode, MotionEdit::Path(_)) && clip.transform.motion_path.is_none())
    {
        return;
    }
    let start = clip.start;
    let add_pin = matches!(mode, MotionEdit::Corners(_)) && clip.transform.corner_pin.is_none();
    app.finish_live_edit();
    super::canvas::set_mode(app, super::canvas::CanvasMode::Select);
    app.player.pause();
    app.preview = None;
    app.state.preview_time = None;
    app.state.playhead = app
        .state
        .playhead
        .max(start)
        .min(app.project().timeline.clip(id).unwrap().end() - Time::from_ticks(1));
    if add_pin {
        app.edit("Add corner pin", |p| {
            let at = p.timeline.find(id).ok_or(EditError::NotFound)?;
            p.timeline.tracks[at.track].clips[at.index]
                .transform
                .corner_pin = Some(CornerPin::default());
            Ok(())
        });
    }
    app.state.canvas.region_edit = None;
    app.state.canvas.cursor_edit = None;
    app.state.canvas.motion_edit = Some(mode);
}

pub fn finish_edit(app: &mut EditorApp) {
    app.finish_live_edit();
    app.state.canvas.motion_edit = None;
}

pub fn tools(ui: &mut Ui, app: &mut EditorApp, clip: &Clip) {
    if ui.button(tr("path-draw")).clicked() {
        begin_edit(app, MotionEdit::Draw(clip.id));
    }
    if ui
        .add_enabled(
            clip.transform.motion_path.is_some(),
            egui::Button::new(tr("path-edit")),
        )
        .clicked()
    {
        begin_edit(app, MotionEdit::Path(clip.id));
    }
    if ui.button(tr("corner-edit")).clicked() {
        begin_edit(app, MotionEdit::Corners(clip.id));
    }
    if app.state.canvas.motion_edit.is_some() && ui.button(tr("path-done")).clicked() {
        finish_edit(app);
    }
}

pub fn properties(ui: &mut Ui, app: &mut EditorApp, clip: &Clip) {
    egui::CollapsingHeader::new(tr("path-title"))
        .default_open(false)
        .show(ui, |ui| {
            tools(ui, app, clip);
            if let Some(original) = &clip.transform.motion_path {
                let mut path = original.clone();
                let mut changed = false;
                let mut easing = path
                    .progress
                    .keyframes
                    .first()
                    .map_or(ct_model::Easing::Linear, |key| key.easing);
                if super::behaviors::easing(ui, &mut easing, "path-easing") {
                    path.set_easing(easing);
                    changed = true;
                }
                let first = path
                    .progress
                    .keyframes
                    .first()
                    .map_or(Time::ZERO, |key| key.time);
                let last = path
                    .progress
                    .keyframes
                    .last()
                    .map_or(clip.duration, |key| key.time);
                let mut duration = (last - first).as_seconds().max(0.001);
                if super::behaviors::number(ui, "path-duration", &mut duration, 0.001..=3600.0) {
                    let old = (last - first).as_seconds().max(0.001);
                    path.progress.map_times(|t| {
                        first + Time::from_seconds((t - first).as_seconds() * duration / old)
                    });
                    changed = true;
                }
                let mut remove = None;
                for (index, point) in path.points.iter_mut().enumerate() {
                    ui.push_id(index, |ui| {
                        ui.horizontal(|ui| {
                            for (axis, key) in ["path-x", "path-y"].into_iter().enumerate() {
                                let r = ui.add(
                                    egui::DragValue::new(&mut point[axis])
                                        .speed(1.0)
                                        .prefix(format!("{}: ", tr(key))),
                                );
                                accessible_name(&r, &format!("{} {}", tr(key), index + 1));
                                changed |= r.changed();
                            }
                            if ui.button(tr("path-remove-point")).clicked() {
                                remove = Some(index);
                            }
                        })
                    });
                }
                if changed {
                    app.edit_clip_live("Edit motion path", clip.id, |c| {
                        c.transform.motion_path = Some(path)
                    });
                }
                if let Some(index) = remove
                    && let Some(command) = commands::RemovePoint::for_selection(app)
                        .get(index)
                        .copied()
                {
                    command.execute(app);
                }
                command_button(ui, app, commands::Command::RemovePath);
            }
        });
    if let Some(pin) = &clip.transform.corner_pin {
        egui::CollapsingHeader::new(tr("corner-title"))
            .default_open(true)
            .show(ui, |ui| {
                let local = app.local_time(clip);
                for (index, point) in pin.points.iter().enumerate() {
                    ui.push_id(("pin", index), |ui| {
                        ui.label(tr(corner_label(index)));
                        let mut value = point.at(local);
                        let mut changed = false;
                        ui.horizontal(|ui| {
                            for (axis, key) in ["path-x", "path-y"].into_iter().enumerate() {
                                let r = ui.add(
                                    egui::DragValue::new(&mut value[axis])
                                        .speed(0.005)
                                        .range(-2.0..=3.0)
                                        .max_decimals(3),
                                );
                                accessible_name(
                                    &r,
                                    &format!("{} {}", tr(corner_label(index)), tr(key)),
                                );
                                changed |= r.changed();
                            }
                        });
                        if changed {
                            app.edit_clip_live("Edit corner pin", clip.id, |c| {
                                if let Some(pin) = &mut c.transform.corner_pin {
                                    pin.points[index].set_at(local, value, false);
                                }
                            });
                        }
                    });
                }
                command_button(ui, app, commands::Command::AddCornerKeys);
                command_button(ui, app, commands::Command::RemoveCornerKeys);
                command_button(ui, app, commands::Command::RemoveCorners);
                if ct_render::Projective2::quad(pin.at(local)).is_none() {
                    ui.colored_label(Color32::YELLOW, tr("corner-invalid"));
                }
            });
    }
}

fn command_button(ui: &mut Ui, app: &mut EditorApp, command: commands::Command) {
    if ui
        .add_enabled(command.enabled(app), egui::Button::new(command.label()))
        .clicked()
    {
        command.execute(app);
    }
}

fn corner_label(index: usize) -> &'static str {
    [
        "corner-top-left",
        "corner-top-right",
        "corner-bottom-right",
        "corner-bottom-left",
    ][index]
}

/// Returns true while this editor owns the canvas interaction.
pub fn overlay(
    ui: &mut Ui,
    app: &mut EditorApp,
    response: &egui::Response,
    rect: Rect,
    scale: f32,
) -> bool {
    let Some(mode) = app.state.canvas.motion_edit else {
        return false;
    };
    let id = match mode {
        MotionEdit::Draw(id) | MotionEdit::Path(id) | MotionEdit::Corners(id) => id,
    };
    if app.state.selection.as_slice() != [id] {
        app.state.canvas.motion_edit = None;
        return false;
    }
    let Some(clip) = app.project().timeline.clip(id).cloned() else {
        return false;
    };
    if !clip.contains(app.shown_time()) {
        return true;
    }
    let canvas = app.canvas_size();
    let center = [canvas[0] as f32 / 2.0, canvas[1] as f32 / 2.0];
    let Some(track) = app.project().timeline.find(id).map(|at| at.track) else {
        return true;
    };
    let camera = ct_engine::camera::for_track(app.project(), track, app.shown_time());
    let to_canvas = |point: Pos2| {
        let v = (point - rect.min) / scale;
        camera.invert([v.x, v.y])
    };
    let to_screen = |point: [f32; 2]| {
        let point = camera.apply(point);
        rect.min + vec2(point[0], point[1]) * scale
    };
    let position = clip.transform.position.at(app.local_time(&clip));
    let path_point = |p: Pos2| {
        let p = to_canvas(p);
        [
            p[0] - center[0] - position[0],
            p[1] - center[1] - position[1],
        ]
    };
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.finish_live_edit();
        app.state.canvas.motion_edit = None;
        return true;
    }
    if mode == MotionEdit::Draw(id) {
        ui.painter().text(
            rect.left_top() + vec2(8.0, 8.0),
            egui::Align2::LEFT_TOP,
            tr("path-draw-hint"),
            egui::FontId::proportional(13.0),
            Color32::WHITE,
        );
        if response.drag_started()
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
        {
            app.finish_live_edit();
            app.player.pause();
            let point = path_point(origin);
            app.edit_clip_live("Draw motion path", id, |c| {
                c.transform.motion_path = Some(MotionPath::new(vec![point], c.duration))
            });
        }
        if response.dragged()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let point = path_point(pointer);
            app.edit_clip_live("Draw motion path", id, |c| {
                if let Some(path) = &mut c.transform.motion_path
                    && path.points.last().is_none_or(|last| {
                        (last[0] - point[0]).hypot(last[1] - point[1]) * scale * camera.scale > 8.0
                    })
                {
                    path.points.push(point);
                }
            });
        }
        if response.drag_stopped() {
            app.finish_live_edit();
            app.state.canvas.motion_edit = Some(MotionEdit::Path(id));
        }
    }
    if let Some(path) = &clip.transform.motion_path {
        let point_screen = |p: [f32; 2]| {
            to_screen([
                p[0] + center[0] + position[0],
                p[1] + center[1] + position[1],
            ])
        };
        let points = (0..=100)
            .map(|i| point_screen(path.point(i as f32 / 100.0)))
            .collect();
        ui.painter().add(egui::Shape::line(
            points,
            Stroke::new(2.0, brand::ACCENT_HOVER),
        ));
        if mode == MotionEdit::Path(id) {
            for (index, point) in path.points.iter().enumerate() {
                let at = point_screen(*point);
                ui.painter().circle_filled(at, 5.0, Color32::WHITE);
                let r = ui.interact(
                    Rect::from_center_size(at, vec2(16.0, 16.0)),
                    ui.id().with(("motion-node", index)),
                    Sense::drag(),
                );
                let name = format!("{} {}", tr("path-point"), index + 1);
                r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name));
                accessible_name(&r, &name);
                if r.drag_started() {
                    app.finish_live_edit();
                    app.player.pause();
                }
                if r.dragged()
                    && let Some(p) = r.interact_pointer_pos()
                {
                    let p = path_point(p);
                    app.edit_clip_live("Move path point", id, |c| {
                        if let Some(path) = &mut c.transform.motion_path
                            && let Some(point) = path.points.get_mut(index)
                        {
                            *point = p;
                        }
                    });
                }
                if r.drag_stopped() {
                    app.finish_live_edit();
                }
            }
            if response.double_clicked()
                && let Some(point) = response.interact_pointer_pos()
            {
                let point = path_point(point);
                app.edit("Add path point", |p| {
                    let r = p.timeline.find(id).ok_or(EditError::NotFound)?;
                    if let Some(path) = &mut p.timeline.tracks[r.track].clips[r.index]
                        .transform
                        .motion_path
                    {
                        path.points.push(point);
                    }
                    Ok(())
                });
            }
        }
    }
    if mode == MotionEdit::Corners(id)
        && let Some(pin) = &clip.transform.corner_pin
    {
        let track = app
            .project()
            .timeline
            .find(id)
            .expect("selected clip")
            .track;
        if let Some(placement) =
            ct_engine::composition::placement(app.project(), &clip, track, app.shown_time())
        {
            let local = app.local_time(&clip);
            let points = pin
                .at(local)
                .map(|[x, y]| to_screen(placement.full_transform.apply(x, y)));
            for index in 0..4 {
                ui.painter().line_segment(
                    [points[index], points[(index + 1) % 4]],
                    Stroke::new(2.0, brand::ACCENT_HOVER),
                );
                ui.painter()
                    .circle_filled(points[index], 6.0, Color32::WHITE);
                let r = ui.interact(
                    Rect::from_center_size(points[index], vec2(18.0, 18.0)),
                    ui.id().with(("corner", index)),
                    Sense::drag(),
                );
                let name = format!("{}: {}", tr("corner-handle"), tr(corner_label(index)));
                r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name));
                accessible_name(&r, &name);
                if r.drag_started() {
                    app.finish_live_edit();
                    app.player.pause();
                }
                if r.dragged()
                    && let Some(pointer) = r.interact_pointer_pos()
                    && let Some(value) = placement.full_transform.invert(to_canvas(pointer))
                {
                    app.edit_clip_live("Move corner", id, |c| {
                        if let Some(pin) = &mut c.transform.corner_pin {
                            pin.points[index].set_at(
                                local,
                                value.map(|v| v.clamp(-2.0, 3.0)),
                                false,
                            );
                        }
                    });
                }
                if r.drag_stopped() {
                    app.finish_live_edit();
                }
            }
        }
    }
    true
}
