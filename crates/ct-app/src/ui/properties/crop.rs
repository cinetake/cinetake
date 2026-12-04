//! Crop keyframes use one rectangle channel, shared by numeric and canvas edits.
use crate::app::EditorApp;
use crate::ui::direction::GridExt as _;
use crate::ui::widgets::{accessible_name, icon_button};
use ct_i18n::tr;
use ct_model::{Animatable, Clip, ClipId, ClipSource, Time};
use egui::{DragValue, Grid, Ui};
use egui_phosphor::regular as icon;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Previous,
    Toggle,
    Next,
}

impl Command {
    pub fn label(self) -> String {
        tr(match self {
            Self::Previous => "crop-keyframes-previous",
            Self::Toggle => "crop-keyframes-toggle",
            Self::Next => "crop-keyframes-next",
        })
    }

    pub fn enabled(self, app: &EditorApp) -> bool {
        let Some(clip) = selected(app) else {
            return false;
        };
        match self {
            Self::Toggle => editable(app, clip.id),
            _ => neighbor(clip, app.local_time(clip), self).is_some(),
        }
    }

    pub fn execute(self, app: &mut EditorApp) {
        if !self.enabled(app) {
            return;
        }
        let clip = selected(app).unwrap();
        let id = clip.id;
        let local = app.local_time(clip);
        if self == Self::Toggle {
            app.edit("Toggle crop keyframe", |project| {
                let at = project
                    .timeline
                    .find(id)
                    .ok_or(ct_model::EditError::NotFound)?;
                let crop = &mut project.timeline.tracks[at.track].clips[at.index]
                    .transform
                    .crop;
                if !crop.remove_keyframe(local) {
                    crop.value = ct_model::animation::crop::editable(crop.value);
                    let value = ct_model::animation::crop::editable(crop.at(local));
                    crop.set_at(local, value, true);
                }
                Ok(())
            });
        } else if let Some(time) = neighbor(clip, local, self) {
            let time = clip.start + time;
            app.finish_live_edit();
            app.player.pause();
            app.state.preview_time = None;
            app.state.playhead = time;
            app.player.seek(time);
        }
    }
}

fn selected(app: &EditorApp) -> Option<&Clip> {
    let [id] = app.state.selection.as_slice() else {
        return None;
    };
    app.project()
        .timeline
        .clip(*id)
        .filter(|clip| clip.source.has_video() && !matches!(clip.source, ClipSource::Annotation(_)))
}

fn editable(app: &EditorApp, id: ClipId) -> bool {
    !app.is_focused_scope_locked()
        && app
            .project()
            .timeline
            .find(id)
            .is_some_and(|at| !app.project().timeline.tracks[at.track].locked)
}

fn neighbor(clip: &Clip, local: Time, command: Command) -> Option<Time> {
    let times = clip
        .transform
        .crop
        .keyframes
        .iter()
        .map(|key| key.time)
        .filter(|time| *time >= Time::ZERO && *time < clip.duration);
    match command {
        Command::Previous => times.filter(|time| *time < local).max(),
        Command::Next => times.filter(|time| *time > local).min(),
        Command::Toggle => None,
    }
}

pub(crate) fn set_at(crop: &mut Animatable<[f32; 4]>, local: Time, value: [f32; 4]) {
    crop.value = ct_model::animation::crop::editable(crop.value);
    crop.set_at(local, ct_model::animation::crop::editable(value), false);
}

pub(super) fn show(ui: &mut Ui, app: &mut EditorApp, id: ClipId, clip: &Clip, local: Time) {
    let sampled = clip.transform.crop.at(local);
    Grid::new("clip_crop")
        .num_columns(4)
        .spacing([6.0, 6.0])
        .show_in_direction(ui, |ui| {
            for (index, label) in [
                "prop-crop-left",
                "prop-crop-top",
                "prop-crop-right",
                "prop-crop-bottom",
            ]
            .into_iter()
            .enumerate()
            {
                ui.label(tr(label));
                let mut percent = sampled[index] * 100.0;
                let response = ui.add_enabled(
                    editable(app, id),
                    DragValue::new(&mut percent)
                        .speed(0.2)
                        .range(0.0..=crate::ui::stage::crop::maximum(sampled, index) * 100.0)
                        .clamp_existing_to_range(false)
                        .suffix(" %")
                        .max_decimals(1),
                );
                accessible_name(&response, &tr(label));
                if response.drag_started() {
                    app.finish_live_edit();
                    app.player.pause();
                }
                if response.changed() {
                    app.player.pause();
                    let mut crop = sampled;
                    crop[index] = percent / 100.0;
                    app.edit_clip_live("Crop", id, |clip| {
                        set_at(&mut clip.transform.crop, local, crop)
                    });
                }
                if index % 2 == 1 {
                    ui.end_row();
                }
            }
        });
    ui.horizontal(|ui| {
        for (command, glyph) in [
            (Command::Previous, icon::CARET_LEFT),
            (Command::Toggle, icon::DIAMOND),
            (Command::Next, icon::CARET_RIGHT),
        ] {
            let label = if command == Command::Toggle {
                tr(if clip.transform.crop.has_keyframe_at(local) {
                    "crop-keyframes-remove"
                } else {
                    "crop-keyframes-add"
                })
            } else {
                command.label()
            };
            if icon_button(ui, glyph, &label, command.enabled(app)).clicked() {
                command.execute(app);
            }
        }
        let index = clip
            .transform
            .crop
            .keyframes
            .partition_point(|key| key.time <= local)
            .checked_sub(1);
        let mut easing = index.map_or(ct_model::Easing::default(), |i| {
            clip.transform.crop.keyframes[i].easing
        });
        ui.add_enabled_ui(editable(app, id) && index.is_some(), |ui| {
            if crate::ui::behaviors::easing(ui, &mut easing, "crop-keyframes-easing") {
                app.edit("Crop easing", |project| {
                    let at = project
                        .timeline
                        .find(id)
                        .ok_or(ct_model::EditError::NotFound)?;
                    let crop = &mut project.timeline.tracks[at.track].clips[at.index]
                        .transform
                        .crop;
                    if let Some(key) = index.and_then(|i| crop.keyframes.get_mut(i)) {
                        key.easing = easing;
                    }
                    Ok(())
                });
            }
        });
    });
}
