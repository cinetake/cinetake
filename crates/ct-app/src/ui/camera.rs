//! Composition camera controls use the focused timeline's clock, independently of clips.
use crate::ui::direction::GridExt as _;
use crate::{app::EditorApp, theme::Palette, ui::widgets::accessible_name};
use ct_i18n::tr;
use ct_model::{
    Time,
    camera::{CameraError, CameraView},
};
use egui::{DragValue, Grid, RichText, Ui};
use egui_phosphor::regular as icon;

mod commands;
mod overview;
#[cfg(test)]
mod tests;
pub use commands::Command;

#[derive(Default)]
pub struct State {
    pub composition: bool,
    renderer: Option<crate::canvas_render::CanvasRenderer>,
    overview_cache: ct_engine::scene_cache::SceneCache,
    drag: Option<overview::Drag>,
}

impl State {
    pub(crate) fn reload_sources(&mut self) {
        self.overview_cache = Default::default();
    }
}

pub fn error_key(error: &CameraError) -> &'static str {
    match error {
        CameraError::MixedTracks => "camera-error-mixed-tracks",
        CameraError::CaptionOwnership => "camera-error-caption-ownership",
        CameraError::ActiveChild => "camera-error-active-child",
        CameraError::PrecisionLimit => "camera-error-precision",
        CameraError::InvalidView => "camera-error-view",
        CameraError::InvalidKeys => "camera-error-keys",
        CameraError::InvalidTime => "camera-error-time",
    }
}

pub fn open(app: &mut EditorApp) {
    app.finish_live_edit();
    app.state.camera.drag = None;
    app.state.camera.composition = true;
    app.state.active_tool = crate::ui::tools::Tool::Animations;
    app.settings.show_tools = true;
}

pub fn is_dragging(app: &EditorApp) -> bool {
    app.state.camera.drag.is_some()
}

pub fn open_clip_zoom(app: &mut EditorApp) {
    app.finish_live_edit();
    app.state.camera.drag = None;
    app.state.camera.composition = false;
    app.state.active_tool = crate::ui::tools::Tool::Animations;
    app.settings.show_tools = true;
}

pub fn drawer(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    ui.horizontal_wrapped(|ui| {
        for (composition, key) in [(true, "camera-title"), (false, "camera-clip-zoom")] {
            if ui
                .selectable_label(app.state.camera.composition == composition, tr(key))
                .clicked()
            {
                if composition {
                    open(app);
                } else {
                    crate::ui::zoom_pan::ZoomCommand::Open.execute(app);
                }
            }
        }
    });
    ui.separator();
    if app.state.camera.composition {
        egui::ScrollArea::vertical()
            .id_salt("composition_camera")
            .show(ui, |ui| {
                // Keep text and controls clear of egui's floating scroll bar.
                ui.set_max_width((ui.available_width() - 8.0).max(1.0));
                show(ui, app, palette);
            });
    } else {
        egui::ScrollArea::vertical()
            .id_salt("clip_zoom")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Preserve this gutter when the child is narrower, so the floating
                // scroll bar cannot cover the zoom frame's right corner handle.
                ui.set_max_width((ui.available_width() - 8.0).max(1.0));
                crate::ui::zoom_pan::show(ui, app, palette);
            });
    }
}

fn show(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    ui.add(
        egui::Label::new(
            RichText::new(tr("camera-hint"))
                .small()
                .color(palette.text_weak),
        )
        .wrap(),
    );
    if app.project().timeline.camera.is_none() {
        command_button(ui, app, Command::Enable);
        return;
    }
    overview::show(ui, app);
    let time = app.state.playhead;
    let camera = app.project().timeline.camera.as_ref().unwrap().clone();
    let sampled = camera.at(time);
    Grid::new("camera_values")
        .num_columns(2)
        .show_in_direction(ui, |ui| {
            for (index, key) in ["camera-center-x", "camera-center-y", "camera-zoom"]
                .into_iter()
                .enumerate()
            {
                crate::ui::direction::cells(
                    ui,
                    |ui| {
                        ui.label(tr(key));
                    },
                    |ui| {
                        let mut value = if index == 2 {
                            100.0 / sampled.extent
                        } else {
                            sampled.center[index] * 100.0
                        };
                        let range = if index == 2 {
                            100.0..=2000.0
                        } else {
                            sampled.extent * 50.0..=100.0 - sampled.extent * 50.0
                        };
                        let response = ui.add_enabled(
                            !app.is_focused_scope_locked(),
                            DragValue::new(&mut value)
                                .range(range)
                                .clamp_existing_to_range(false)
                                .speed(0.25)
                                .max_decimals(2)
                                .suffix(tr("camera-percent-suffix")),
                        );
                        accessible_name(&response, &tr(key));
                        if response.drag_started() {
                            app.finish_live_edit();
                            app.player.pause();
                        }
                        if response.changed() {
                            let mut view = app
                                .project_before_control_edit(response.id)
                                .timeline
                                .camera
                                .as_ref()
                                .map_or(sampled, |camera| camera.at(time));
                            if index == 2 {
                                view.extent = 100.0 / value;
                            } else {
                                view.center[index] = value / 100.0;
                            }
                            set_view(app, response.id, time, view);
                        }
                        if response.drag_stopped() || response.lost_focus() {
                            app.finish_live_edit();
                        }
                    },
                );
            }
        });
    ui.horizontal(|ui| {
        for (command, glyph) in [
            (Command::PreviousKey, icon::CARET_LEFT),
            (
                if camera.view.has_keyframe_at(time) {
                    Command::RemoveKey
                } else {
                    Command::AddKey
                },
                icon::DIAMOND,
            ),
            (Command::NextKey, icon::CARET_RIGHT),
        ] {
            if crate::ui::widgets::icon_button(ui, glyph, &command.label(), command.enabled(app))
                .clicked()
            {
                command.execute(app);
            }
        }
    });
    let key = camera
        .view
        .keyframes
        .partition_point(|key| key.time <= time)
        .checked_sub(1);
    let mut easing = key.map_or(ct_model::Easing::default(), |index| {
        camera.view.keyframes[index].easing
    });
    ui.add_enabled_ui(!app.is_focused_scope_locked() && key.is_some(), |ui| {
        if crate::ui::behaviors::easing(ui, &mut easing, "camera-easing") {
            app.edit("Camera easing", |project| {
                if let Some(camera) = &mut project.timeline.camera
                    && let Some(key) = key.and_then(|index| camera.view.keyframes.get_mut(index))
                {
                    key.easing = easing;
                }
                Ok(())
            });
        }
    });
    egui::ScrollArea::vertical()
        .id_salt("camera_keys")
        .max_height(110.0)
        .show_rows(ui, 22.0, camera.view.keyframes.len(), |ui, rows| {
            for index in rows {
                let key = &camera.view.keyframes[index];
                if ui
                    .selectable_label(key.time == time, key.time.timecode(app.frame_rate()))
                    .clicked()
                {
                    seek(app, key.time);
                }
            }
        });
    ui.horizontal_wrapped(|ui| {
        command_button(ui, app, Command::Reset);
        command_button(ui, app, Command::Remove);
    });
    ui.separator();
    ui.label(tr("camera-tracks"));
    let tracks: Vec<_> =
        app.project()
            .timeline
            .tracks
            .iter()
            .enumerate()
            .map(|(index, track)| {
                (
                    index,
                    track.name.clone().unwrap_or_else(|| {
                        ct_i18n::tr!("timeline-track", index = (index + 1) as i64)
                    }),
                    !track.camera_exempt,
                    track.locked,
                )
            })
            .collect();
    for (index, name, mut follow, locked) in tracks {
        let label = ct_i18n::tr!("camera-track-follow", name = name);
        if ui
            .add_enabled(
                !locked && !app.is_focused_scope_locked(),
                egui::Checkbox::new(&mut follow, label),
            )
            .changed()
        {
            commands::set_track_follow(app, index, follow);
        }
    }
    captions_follow(ui, app);
}

pub fn captions_follow(ui: &mut Ui, app: &mut EditorApp) {
    let mut follow = app.project().timeline.captions.camera_follow;
    if ui
        .add_enabled(
            !app.is_focused_scope_locked(),
            egui::Checkbox::new(&mut follow, tr("camera-captions-follow")),
        )
        .on_hover_text(tr("camera-captions-follow-hint"))
        .changed()
    {
        commands::set_captions_follow(app, follow);
    }
}

fn command_button(ui: &mut Ui, app: &mut EditorApp, command: Command) {
    if ui
        .add_enabled(command.enabled(app), egui::Button::new(command.label()))
        .clicked()
    {
        command.execute(app);
    }
}

fn seek(app: &mut EditorApp, time: Time) {
    app.finish_live_edit();
    app.player.pause();
    app.state.preview_time = None;
    app.state.playhead = time;
    app.player.seek(time);
}

fn set_view(app: &mut EditorApp, id: egui::Id, time: Time, view: CameraView) {
    if app.is_focused_scope_locked() {
        return;
    }
    app.player.pause();
    app.state.preview_time = None;
    let view = view.clamped();
    let Some(mut candidate) = app.project().timeline.camera.clone() else {
        return;
    };
    candidate.view.set_at(time, view, false);
    if let Err(error) = candidate.validate() {
        app.notify_edit_error(&ct_model::EditError::Camera(error));
        return;
    }
    app.edit_project_live_from_start(id, "Composition camera", |project| {
        project.timeline.camera = Some(candidate);
        Ok(())
    });
}
