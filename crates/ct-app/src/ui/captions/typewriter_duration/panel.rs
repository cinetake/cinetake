use super::{apply, can_open, cancel, open, set_duration, sync};
use crate::{EditorApp, ui::widgets::accessible_name};
use ct_i18n::tr;
use ct_model::{Time, captions::CaptionId};
use egui::{DragValue, Ui};

pub fn show(ui: &mut Ui, app: &mut EditorApp, id: CaptionId) {
    sync(app);
    if app.state.timeline.captions.typewriter_duration.is_none()
        && ui
            .add_enabled(
                can_open(app, id),
                egui::Button::new(tr("cap-typewriter-duration-edit")),
            )
            .clicked()
    {
        open(app, id);
    }
    let Some(draft) = app.state.timeline.captions.typewriter_duration.as_mut() else {
        return;
    };
    if draft.cue != id {
        return;
    }
    let (value, maximum, custom) = (draft.duration, draft.cue_duration, draft.custom);
    let reveal = std::mem::take(&mut draft.reveal_field);
    if custom {
        ui.label(tr("cap-typewriter-duration-custom"));
    }
    ui.label(
        egui::RichText::new(tr("cap-typewriter-duration-help"))
            .small()
            .weak(),
    );
    let mut milliseconds = value.as_seconds() * 1000.0;
    ui.horizontal(|ui| {
        ui.label(tr("cap-typewriter-duration"));
        let response = ui.add(
            DragValue::new(&mut milliseconds)
                .speed(1.0)
                .range(0.0..=maximum.as_seconds() * 1000.0)
                .max_decimals(9),
        );
        accessible_name(&response, &tr("cap-typewriter-duration"));
        if reveal {
            response.scroll_to_me(Some(egui::Align::Center));
        }
        if response.changed() && milliseconds.is_finite() {
            set_duration(app, Time::from_seconds(milliseconds / 1000.0));
        }
    });
    ui.horizontal_wrapped(|ui| {
        if ui.button(tr("cap-typewriter-duration-apply")).clicked() {
            apply(app);
        }
        if ui.button(tr("cap-typewriter-duration-cancel")).clicked() {
            cancel(app);
        }
    });
}
