//! Separate LUT purpose: review, asynchronous preparation, then ready authority.
use super::*;
use crate::automation::runtime::{LutInputState, View};
pub(super) fn show(ui: &mut Ui, app: &mut EditorApp, view: &View, intent: &mut Intent) {
    ui.separator();
    ui.label(RichText::new(tr("automation-lut-input")).strong());
    ui.small(tr("automation-lut-help"));
    intent.choose_lut = ui
        .add_enabled(
            view.enabled && !view.retiring && !app.automation.is_busy(),
            egui::Button::new(tr("automation-choose-lut")),
        )
        .clicked();
    if let Some(lut) = &view.lut_input {
        content(ui, app, &lut.path);
        match lut.state {
            LutInputState::Review => {
                intent.approve_lut = ui
                    .add_enabled(
                        view.enabled && !view.retiring && !app.automation.is_busy(),
                        egui::Button::new(tr("automation-approve-lut")),
                    )
                    .clicked();
            }
            LutInputState::Preparing => {
                ui.label(tr("automation-lut-preparing"));
            }
            LutInputState::Ready => {
                if let Some(grant) = lut.grant {
                    ui.label(ct_i18n::tr!(
                        "automation-lut-ready",
                        grant = grant.to_string()
                    ));
                }
            }
            LutInputState::Failed => {
                ui.label(tr("automation-lut-failed"));
                if let Some(error) = &lut.error {
                    content(ui, app, error);
                }
            }
        }
        intent.cancel_lut = ui.button(tr("automation-cancel-lut")).clicked();
    }
}
