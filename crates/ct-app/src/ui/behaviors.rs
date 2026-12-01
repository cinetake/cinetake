//! Behavior presets and their local clocks, plus path and perspective tools.

use super::widgets::accessible_name;
use crate::app::EditorApp;
use crate::theme::Palette;
use crate::ui::widgets::ComboBoxExt as _;
use ct_i18n::tr;
use ct_model::behavior::{Behavior, BehaviorKind, BehaviorPhase};
use ct_model::{Clip, ClipId, Easing, EditError, Time};
use egui::{DragValue, RichText, ScrollArea, Ui};
pub mod commands;

#[derive(Debug, Clone, Copy)]
pub struct BehaviorPreset {
    pub kind: BehaviorKind,
    pub phase: BehaviorPhase,
}

pub fn apply(app: &mut EditorApp, ids: &[ClipId], preset: BehaviorPreset) {
    if app.is_focused_scope_locked() {
        return;
    }
    app.edit("Add behavior", |project| {
        for id in ids {
            let r = project.timeline.find(*id).ok_or(EditError::NotFound)?;
            if project.timeline.tracks[r.track].locked {
                continue;
            }
            let clip = &mut project.timeline.tracks[r.track].clips[r.index];
            if clip.source.has_video() {
                clip.transform.behaviors.push(Behavior::new(
                    preset.kind,
                    preset.phase,
                    clip.duration,
                ));
            }
        }
        Ok(())
    });
}

pub fn show(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    ScrollArea::vertical().show(ui, |ui| {
        ui.label(
            RichText::new(tr("behavior-hint"))
                .small()
                .color(palette.text_weak),
        );
        let salt = ui.id().with("behavior-phase");
        let mut phase = ui.data_mut(|data| {
            data.get_temp::<BehaviorPhase>(salt)
                .unwrap_or(BehaviorPhase::Entry)
        });
        ui.horizontal_wrapped(|ui| {
            for value in BehaviorPhase::ALL {
                ui.selectable_value(&mut phase, value, tr(value.label()));
            }
        });
        ui.data_mut(|data| data.insert_temp(salt, phase));
        for kind in BehaviorKind::ALL {
            let response =
                ui.add(egui::Button::new(tr(kind.label())).sense(egui::Sense::click_and_drag()));
            let preset = BehaviorPreset { kind, phase };
            response.dnd_set_drag_payload(preset);
            if response.clicked() {
                apply(app, &app.state.selection.clone(), preset);
            }
        }
        let selected = app
            .state
            .selection
            .first()
            .and_then(|id| app.project().timeline.clip(*id))
            .cloned();
        if let Some(clip) = selected.filter(|c| c.source.has_video()) {
            ui.separator();
            super::motion_canvas::tools(ui, app, &clip);
        } else {
            ui.label(tr("behavior-select"));
        }
    });
}

pub fn properties(ui: &mut Ui, app: &mut EditorApp, clip: &Clip) {
    egui::CollapsingHeader::new(tr("tool-behaviors"))
        .default_open(!clip.transform.behaviors.is_empty())
        .show(ui, |ui| {
            for (index, original) in clip.transform.behaviors.iter().enumerate() {
                ui.push_id(index, |ui| {
                    let mut behavior = original.clone();
                    ui.horizontal(|ui| {
                        ui.strong(format!(
                            "{} · {}",
                            tr(behavior.kind.label()),
                            tr(behavior.phase.label())
                        ));
                        if let Some(command) = commands::Command::capture(app, clip.id, index) {
                            let response = ui.add_enabled(
                                command.enabled(app),
                                egui::Button::new(tr("behavior-remove")),
                            );
                            accessible_name(&response, &command.label());
                            if response.clicked() {
                                command.execute(app);
                            }
                        }
                    });
                    let mut changed = false;
                    let first = behavior
                        .progress
                        .keyframes
                        .first()
                        .map_or(Time::ZERO, |key| key.time);
                    let end = behavior
                        .progress
                        .keyframes
                        .last()
                        .map_or(clip.duration, |key| key.time);
                    let mut start = first.as_seconds();
                    let mut duration = (end - first).as_seconds().max(0.001);
                    changed |= number(ui, "behavior-start", &mut start, -3600.0..=3600.0);
                    changed |= number(ui, "behavior-duration", &mut duration, 0.001..=3600.0);
                    if start != first.as_seconds()
                        || duration != (end - first).as_seconds().max(0.001)
                    {
                        let new_start = Time::from_seconds(start);
                        let old = (end - first).as_seconds().max(0.001);
                        behavior.progress.map_times(|time| {
                            new_start
                                + Time::from_seconds((time - first).as_seconds() * duration / old)
                        });
                    }
                    let amount = ui.add(
                        DragValue::new(&mut behavior.amount)
                            .speed(0.01)
                            .range(0.0..=1000.0)
                            .prefix(format!("{}: ", tr("behavior-amount"))),
                    );
                    accessible_name(&amount, &tr("behavior-amount"));
                    changed |= amount.changed();
                    let cycles = ui.add(
                        DragValue::new(&mut behavior.cycles)
                            .speed(0.1)
                            .range(0.1..=100.0)
                            .prefix(format!("{}: ", tr("behavior-cycles"))),
                    );
                    accessible_name(&cycles, &tr("behavior-cycles"));
                    changed |= cycles.changed();
                    let mut ease = behavior
                        .progress
                        .keyframes
                        .first()
                        .map_or(Easing::Linear, |key| key.easing);
                    if easing(ui, &mut ease, "behavior-easing") {
                        for key in &mut behavior.progress.keyframes {
                            key.easing = ease;
                        }
                        changed = true;
                    }
                    if changed {
                        app.edit_clip_live("Change behavior", clip.id, |c| {
                            if let Some(value) = c.transform.behaviors.get_mut(index) {
                                *value = behavior;
                            }
                        });
                    }
                    ui.separator();
                });
            }
        });
    super::motion_canvas::properties(ui, app, clip);
}

pub fn number(
    ui: &mut Ui,
    key: &str,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
) -> bool {
    let r = ui.add(
        DragValue::new(value)
            .speed(0.01)
            .range(range)
            .prefix(format!("{}: ", tr(key)))
            .max_decimals(3),
    );
    accessible_name(&r, &tr(key));
    r.changed()
}

pub fn easing(ui: &mut Ui, value: &mut Easing, label: &str) -> bool {
    let before = *value;
    let response = egui::ComboBox::from_id_salt(label)
        .selected_text(easing_label(*value))
        .show_choices(ui, |ui| {
            for easing in Easing::ALL {
                ui.selectable_value(value, easing, easing_label(easing));
            }
        });
    accessible_name(&response.response, &tr(label));
    before != *value
}

fn easing_label(value: Easing) -> String {
    tr(match value {
        Easing::Linear => "behavior-linear",
        Easing::EaseIn => "behavior-ease-in",
        Easing::EaseOut => "behavior-ease-out",
        Easing::EaseInOut => "behavior-ease-in-out",
        Easing::Hold => "behavior-hold",
    })
}
