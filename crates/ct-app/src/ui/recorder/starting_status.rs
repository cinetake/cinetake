//! Recorder startup status shared by the real bar and generated UI scenarios.

use ct_i18n::tr;
use egui::Ui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Cancel,
    Retry,
}

pub fn starting_status_panel(
    ui: &mut Ui,
    cancelling: bool,
    error: Option<&str>,
) -> egui::InnerResponse<Option<Command>> {
    ui.scope(|ui| {
        // The capture-excluded bar stays dark without changing the editor theme.
        *ui.visuals_mut() = egui::Visuals::dark();
        ui.visuals_mut().override_text_color = Some(egui::Color32::WHITE);
        crate::ui::direction::vertical(ui, |ui| {
            let status = tr(if cancelling {
                "recorder-start-canceling"
            } else {
                "recorder-starting"
            });
            ui.horizontal_wrapped(|ui| {
                let spinner = ui.spinner();
                crate::ui::widgets::accessible_name(&spinner, &status);
                ui.label(status);
            });
            if let Some(error) = error {
                ui.label(ct_i18n::tr!(
                    "recorder-start-background-failed",
                    error = error
                ));
            }
            let mut command = None;
            if error.is_some() || !cancelling {
                ui.horizontal_wrapped(|ui| {
                    if error.is_some() && ui.button(tr("recorder-start-retry")).clicked() {
                        command = Some(Command::Retry);
                    }
                    if !cancelling && ui.button(tr("dialog-cancel")).clicked() {
                        command = Some(Command::Cancel);
                    }
                });
            }
            command
        })
        .inner
    })
}
