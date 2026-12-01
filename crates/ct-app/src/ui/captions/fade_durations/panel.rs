use super::{Edge, apply, cancel, set_edge, sync};
use crate::app::EditorApp;
use crate::ui::captions::commands::Command;
use crate::ui::widgets::accessible_name;
use ct_i18n::tr;
use ct_model::Time;
use ct_model::captions::CaptionId;
use egui::{DragValue, Ui};

pub fn show(ui: &mut Ui, app: &mut EditorApp, id: CaptionId) {
    sync(app);
    if app.state.caption_fade.is_none() {
        let command = Command::EditFadeDurations;
        if ui
            .add_enabled(
                command.enabled_for(app, id),
                egui::Button::new(command.label()),
            )
            .clicked()
        {
            command.execute_for(app, id);
        }
    }
    let Some(draft) = app.state.caption_fade.as_mut() else {
        return;
    };
    if draft.cue != id {
        return;
    }
    let (entry, exit, duration, custom) = (draft.entry, draft.exit, draft.duration, draft.custom);
    let reveal = std::mem::take(&mut draft.reveal_entry);
    if custom {
        ui.label(tr("cap-fade-durations-custom"));
    }
    for (key, edge, value, remaining) in [
        (
            "cap-fade-duration-entry",
            Edge::Entry,
            entry,
            duration - exit,
        ),
        ("cap-fade-duration-exit", Edge::Exit, exit, duration - entry),
    ] {
        let mut milliseconds = value.as_seconds() * 1000.0;
        ui.horizontal(|ui| {
            ui.label(tr(key));
            let response = ui.add(
                DragValue::new(&mut milliseconds)
                    .speed(1.0)
                    .range(0.0..=remaining.as_seconds() * 1000.0)
                    .max_decimals(9),
            );
            accessible_name(&response, &tr(key));
            if reveal && matches!(edge, Edge::Entry) {
                response.scroll_to_me(Some(egui::Align::Center));
            }
            if response.changed() && milliseconds.is_finite() {
                set_edge(app, edge, Time::from_seconds(milliseconds / 1000.0));
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button(tr("cap-fade-durations-apply")).clicked() {
            apply(app);
        }
        if ui.button(tr("cap-fade-durations-cancel")).clicked() {
            cancel(app);
        }
    });
}
