//! B4 presentation only. Returned commands need fresh controller/owner validation.
//! No picker, recording, filesystem, project or session mutation occurs here.
mod fields;
mod guide;
mod model;
mod review;
mod session;
#[cfg(test)]
mod tests;
mod text;

use crate::ui::direction::ShowMirrored as _;
use ct_i18n::tr;
pub(crate) use model::*;
pub(crate) use review::show_review;
pub(crate) use session::show_session;

/// Passive session window plus a distinct busy/review modal. The caller owns open
/// state, candidate identity, cancellation and all eventual worker retirement.
pub(crate) fn show(ctx: &egui::Context, view: &ViewModel, form: &mut ExportForm) -> Actions {
    let mut actions = Actions::default();
    let mut open = true;
    egui::Window::new(tr("take-session-title"))
        .id(egui::Id::new("take_session_window"))
        .open(&mut open)
        .default_width(690.0)
        .default_height(650.0)
        .max_width((ctx.content_rect().width() - 40.0).max(260.0))
        .max_height((ctx.content_rect().height() - 60.0).max(220.0))
        .show_mirrored(ctx, |ui| {
            ui.add_enabled_ui(matches!(view.modal, ModalView::None), |ui| {
                actions = show_session(ui, view);
            });
        });
    if !open {
        actions.commands.push(Action::CloseWindow);
    }
    match &view.modal {
        ModalView::None => {}
        ModalView::Busy {
            stage,
            progress,
            cancellable,
        } => {
            egui::Modal::new(egui::Id::new("take_session_busy")).show_mirrored(ctx, |ui| {
                ui.set_width(430.0_f32.min((ctx.content_rect().width() - 40.0).max(240.0)));
                ui.heading(tr("take-session-title"));
                // Cancel stays above progress and never implies immediate teardown.
                if ui
                    .add_enabled(*cancellable, egui::Button::new(tr("dialog-cancel")))
                    .clicked()
                {
                    actions.commands.push(Action::Cancel);
                }
                ui.label(tr(match stage {
                    JobStage::Opening => "take-session-opening",
                    JobStage::Preparing => "take-session-preparing",
                    JobStage::Verifying => "take-session-verifying",
                    JobStage::Publishing => "take-session-publishing",
                    JobStage::Retiring => "take-session-retiring",
                }));
                ui.spinner();
                if let Some(p) = progress {
                    ui.label(ct_i18n::tr!(
                        "take-session-progress",
                        done = p.done.to_string(),
                        total = p.total.to_string()
                    ));
                    if p.total > 0 {
                        ui.add(egui::ProgressBar::new(
                            (p.done as f64 / p.total as f64).clamp(0.0, 1.0) as f32,
                        ));
                    }
                }
            });
        }
        ModalView::Review(candidate) => {
            let area = egui::Modal::default_area(egui::Id::new("take_session_review"))
                .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 24.0));
            let response = egui::Modal::new(egui::Id::new("take_session_review"))
                .area(area)
                .show_mirrored(ctx, |ui| {
                    ui.set_width(690.0_f32.min((ctx.content_rect().width() - 44.0).max(260.0)));
                    let reviewed = show_review(ui, candidate, form);
                    actions.commands.extend(reviewed.commands);
                    actions.form_changed |= reviewed.form_changed;
                    actions.needs_cjk |= reviewed.needs_cjk;
                });
            if response.should_close() && !response.backdrop_response.clicked() {
                actions.commands.push(Action::CloseReview);
            }
        }
    }
    actions
}
