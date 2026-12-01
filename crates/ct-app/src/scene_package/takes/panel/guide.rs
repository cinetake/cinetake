use super::{text, *};
use crate::ui::widgets::ComboBoxExt as _;
use ct_i18n::tr;
use egui::{Button, ScrollArea, Ui};

pub(super) fn show(ui: &mut Ui, guide: &GuideView, enabled: bool, actions: &mut Actions) {
    ui.strong(tr("take-session-guide"));
    text::field(ui, actions, "take-session-package-id", &guide.package_id);
    text::field(ui, actions, "take-session-project-ref", &guide.project_ref);
    text::field(ui, actions, "take-session-guide-revision", &guide.revision);
    text::format(ui, &guide.format);
    let selected = guide
        .shots
        .iter()
        .find(|s| Some(&s.id) == guide.selected_shot.as_ref());
    if let Some(shot) = selected {
        text::seen(actions, &shot.title);
    }
    ui.add_enabled_ui(enabled, |ui| {
        egui::ComboBox::from_id_salt("take_session_shots")
            .selected_text(
                selected
                    .map(|s| text::display(&s.title, false))
                    .unwrap_or_else(|| tr("take-session-select-shot")),
            )
            .width(ui.available_width())
            .height(200.0)
            .show_choices(ui, |ui| {
                ScrollArea::vertical()
                    .id_salt("take_session_shot_rows")
                    .max_height(180.0)
                    .show_rows(
                        ui,
                        ui.spacing().interact_size.y,
                        guide.shots.len(),
                        |ui, range| {
                            for i in range {
                                let shot = &guide.shots[i];
                                text::seen(actions, &shot.title);
                                let current = Some(&shot.id) == guide.selected_shot.as_ref();
                                ui.push_id(&shot.id, |ui| {
                                    if ui
                                        .add(
                                            Button::selectable(
                                                current,
                                                text::display(&shot.title, false),
                                            )
                                            .truncate(),
                                        )
                                        .clicked()
                                        && !current
                                    {
                                        actions.commands.push(Action::SelectShot(shot.id.clone()));
                                        ui.close();
                                    }
                                });
                            }
                        },
                    );
            });
    });
    if let Some(shot) = selected {
        text::field(ui, actions, "take-session-shot-id", &shot.id);
        text::field(ui, actions, "take-session-shot-revision", &shot.revision);
        if let Some(scene) = &shot.scene {
            text::field(ui, actions, "shotlist-guide-scene", scene);
        }
        text::field(ui, actions, "shotlist-guide-shot-title", &shot.title);
        ui.strong(tr("shotlist-guide-instruction"));
        text::literal(ui, actions, &shot.instruction, true);
        if let Some(narration) = &shot.narration {
            ui.strong(tr("shotlist-guide-narration"));
            text::literal(ui, actions, narration, true);
        }
        if let Some(ticks) = shot.target_flicks {
            ui.label(ct_i18n::tr!(
                "shotlist-guide-target",
                seconds = format!("{:.3}", ticks as f64 / 705_600_000.0),
                ticks = ticks.to_string()
            ));
        }
    }
}
