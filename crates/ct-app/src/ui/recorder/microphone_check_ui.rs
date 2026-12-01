//! Explicit microphone level check in recorder setup.
use super::{RecorderDialog, microphone_check};
use crate::theme::brand;
use ct_i18n::tr;
use egui::Ui;
use std::time::Duration;

pub(super) fn sync(dialog: &mut RecorderDialog) {
    let available = dialog.use_microphone
        && !dialog.microphones.is_empty()
        && dialog
            .microphone
            .as_ref()
            .is_none_or(|name| dialog.microphones.contains(name));
    if !available
        || dialog
            .microphone_check_for
            .as_ref()
            .is_some_and(|device| device != &dialog.microphone)
    {
        dialog.microphone_check.stop();
        dialog.microphone_check_for = None;
    }
    dialog.microphone_check.poll();
}

pub(super) fn show(ui: &mut Ui, dialog: &mut RecorderDialog) {
    use microphone_check::Status;
    sync(dialog);
    if (!dialog.use_microphone || dialog.microphones.is_empty())
        && !dialog.microphone_check.is_busy()
    {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        if dialog.microphone_check.has_worker() {
            if ui
                .add_enabled(
                    !matches!(dialog.microphone_check.status(), Status::Stopping),
                    egui::Button::new(tr("recorder-mic-test-stop")),
                )
                .clicked()
            {
                dialog.microphone_check.stop();
                dialog.microphone_check_for = None;
            }
        } else if ui
            .add_enabled(
                dialog.use_microphone
                    && !dialog.microphones.is_empty()
                    && !dialog.microphone_check.is_busy(),
                egui::Button::new(tr("recorder-mic-test-start")),
            )
            .on_hover_text(tr("recorder-mic-test-help"))
            .clicked()
            && dialog.microphone_check.start(dialog.microphone.clone())
        {
            dialog.microphone_check_for = Some(dialog.microphone.clone());
        }

        match dialog.microphone_check.status() {
            Status::Opening => {
                ui.spinner();
                ui.label(tr("recorder-mic-test-opening"));
            }
            Status::Monitoring => {
                let level = dialog.microphone_check.level();
                let db = (20.0 * level.max(1e-6).log10()).clamp(-60.0, 0.0);
                let text = ct_i18n::tr!("recorder-mic-test-level", db = format!("{db:.0}"));
                let response = ui.add(
                    egui::ProgressBar::new((db + 60.0) / 60.0)
                        .desired_width(180.0)
                        .fill(if level >= 0.95 {
                            brand::RECORD
                        } else {
                            ui.visuals().selection.bg_fill
                        })
                        .text(&text),
                );
                crate::ui::widgets::accessible_name(&response, &text);
            }
            Status::Stopping => {
                ui.spinner();
                ui.label(tr("recorder-mic-test-stopping"));
            }
            Status::Idle | Status::Failed => {
                if dialog.microphone_check.is_busy() {
                    ui.spinner();
                    ui.label(tr("recorder-mic-test-stopping"));
                }
            }
        }
    });
    if let Some(details) = dialog.microphone_check.error() {
        ui.colored_label(
            ui.visuals().error_fg_color,
            ct_i18n::tr!("recorder-mic-test-error", details = details.to_owned()),
        );
    }
    if dialog.microphone_check.is_busy() {
        ui.small(tr("recorder-mic-test-before-recording"));
        ui.ctx().request_repaint_after(Duration::from_millis(50));
    }
}
