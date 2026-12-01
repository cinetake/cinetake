//! Review parsed declaration metadata before publishing a one-shot package grant.
use super::*;
use crate::automation::runtime::{ColorEffectInputState, View};
pub(super) fn show(ui: &mut Ui, app: &mut EditorApp, view: &View, intent: &mut Intent) {
    ui.separator();
    ui.label(RichText::new(tr("automation-color-effect-input")).strong());
    ui.small(tr("automation-color-effect-help"));
    intent.choose_color_effect = ui
        .add_enabled(
            view.enabled
                && !view.retiring
                && !app.automation.is_busy()
                && !app.custom_color.is_open(),
            egui::Button::new(tr("automation-choose-color-effect")),
        )
        .clicked();
    if let Some(effect) = &view.color_effect_input {
        content(ui, app, &effect.path);
        if let Some(name) = &effect.name {
            content(ui, app, name);
        }
        if let Some(author) = &effect.author {
            content(ui, app, author);
        }
        if let Some(license) = &effect.license {
            egui::ScrollArea::vertical()
                .id_salt("automation_effect_license")
                .max_height(120.0)
                .show(ui, |ui| content(ui, app, license));
        }
        match effect.state {
            ColorEffectInputState::Preparing => {
                ui.label(tr("automation-color-effect-preparing"));
            }
            ColorEffectInputState::Review => {
                intent.approve_color_effect = ui
                    .add_enabled(
                        view.enabled
                            && !view.retiring
                            && !app.automation.is_busy()
                            && !app.custom_color.is_open(),
                        egui::Button::new(tr("automation-approve-color-effect")),
                    )
                    .clicked();
            }
            ColorEffectInputState::Ready => {
                if let Some(grant) = effect.grant {
                    ui.label(ct_i18n::tr!(
                        "automation-color-effect-ready",
                        grant = grant.to_string()
                    ));
                }
            }
            ColorEffectInputState::Failed => {
                ui.label(tr("automation-color-effect-failed"));
                if let Some(error) = &effect.error {
                    content(ui, app, error);
                }
            }
        }
        intent.cancel_color_effect = ui.button(tr("automation-cancel-color-effect")).clicked();
    }
}
