use super::{RecoveryState, State, WorkKind};
use crate::ui::direction::ShowMirrored as _;
use ct_i18n::tr;
use std::sync::atomic::Ordering;

impl State {
    pub fn show(&mut self, ctx: &egui::Context, allow_open: bool) {
        if !allow_open || !self.open {
            return;
        }
        let busy = self.is_busy();
        let cancelling = self
            .worker
            .as_ref()
            .is_some_and(|worker| worker.cancel.load(Ordering::Acquire));
        // Share the existing vertical budget rather than adding batch errors below it.
        let body_height = (ctx.content_rect().height() - 260.0).max(96.0);
        let error_height = if self.error.is_some() {
            (body_height / 3.0).min(120.0)
        } else {
            0.0
        };
        let candidate_height = (body_height - error_height).min(340.0);
        let mut selected = None;
        let mut dismissed = Vec::new();
        let mut later = false;
        let mut cancel = false;
        let modal =
            egui::Modal::new(egui::Id::new("recording_recovery")).show_mirrored(ctx, |ui| {
                ui.set_width(600.0f32.min((ctx.content_rect().width() - 48.0).max(280.0)));
                ui.heading(tr("recording-recovery-title"));
                ui.label(tr("recording-recovery-explanation"));
                ui.label(tr("recording-recovery-dismiss-hint"));
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(candidate_height)
                    .show(ui, |ui| {
                        for candidate in &self.candidates {
                            ui.push_id(&candidate.id, |ui| {
                                ui.label(candidate.output.display().to_string());
                                let status = match &candidate.state {
                                    RecoveryState::Interrupted => {
                                        tr("recording-recovery-interrupted")
                                    }
                                    RecoveryState::PendingImport => tr("recording-recovery-ready"),
                                    RecoveryState::Unavailable(error) => ct_i18n::tr!(
                                        "recording-recovery-unavailable",
                                        error = error.clone()
                                    ),
                                };
                                ui.label(status);
                                let available = !busy
                                    && !matches!(candidate.state, RecoveryState::Unavailable(_));
                                ui.horizontal_wrapped(|ui| {
                                    if ui
                                        .add_enabled(
                                            available,
                                            egui::Button::new(tr("recording-recovery-recover")),
                                        )
                                        .clicked()
                                    {
                                        selected = Some(candidate.id.clone());
                                    }
                                    if ui
                                        .add_enabled(
                                            !busy,
                                            egui::Button::new(tr("recording-recovery-dismiss")),
                                        )
                                        .clicked()
                                    {
                                        dismissed.push(candidate.id.clone());
                                    }
                                });
                                ui.separator();
                            });
                        }
                    });
                if let Some((kind, error)) = &self.error {
                    let key = match kind {
                        WorkKind::Dismiss => "recording-recovery-dismiss-error",
                        _ => "recording-recovery-error",
                    };
                    egui::ScrollArea::vertical()
                        .id_salt("recording-recovery-errors")
                        .max_height(error_height)
                        .show(ui, |ui| {
                            ui.colored_label(
                                egui::Color32::LIGHT_RED,
                                ct_i18n::tr!(key, error = error.clone()),
                            );
                        });
                }
                if busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        let key = if cancelling {
                            "recording-recovery-cancelling"
                        } else {
                            match self.worker.as_ref().map(|worker| worker.kind) {
                                Some(WorkKind::Discover) => "recording-recovery-discovering",
                                Some(WorkKind::Dismiss) => "recording-recovery-dismissing",
                                _ => "recording-recovery-working",
                            }
                        };
                        ui.label(tr(key));
                    });
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if busy {
                        cancel = ui
                            .add_enabled(
                                !cancelling,
                                egui::Button::new(tr("recording-recovery-cancel")),
                            )
                            .clicked();
                    } else {
                        later = ui.button(tr("recording-recovery-later")).clicked();
                        if ui
                            .add_enabled(
                                !self.candidates.is_empty(),
                                egui::Button::new(tr("recording-recovery-dismiss-all")),
                            )
                            .clicked()
                        {
                            dismissed = self
                                .candidates
                                .iter()
                                .map(|candidate| candidate.id.clone())
                                .collect();
                        }
                    }
                });
            });
        if cancel || (busy && modal.should_close()) {
            self.cancel();
        } else if later || modal.should_close() {
            self.later();
        } else if let Some(id) = selected {
            self.recover(ctx, &id);
        } else if !dismissed.is_empty() {
            self.dismiss(ctx, dismissed);
        }
    }
}
