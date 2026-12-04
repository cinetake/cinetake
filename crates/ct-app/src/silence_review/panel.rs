use super::*;
use crate::ui::direction::GridExt as _;
use ct_i18n::tr;
use egui::{DragValue, RichText, Ui};

pub fn show(ui: &mut Ui, app: &mut EditorApp) {
    let ctx = ui.ctx().clone();
    update(app, &ctx);
    ui.separator();
    ui.strong(tr("silence-title"));
    ui.label(RichText::new(tr("silence-source-hint")).small());
    egui::Grid::new("silence_settings")
        .num_columns(2)
        .show_in_direction(ui, |ui| {
            let settings = &mut app.silence_review.settings;
            crate::ui::direction::cells(
                ui,
                |ui| {
                    ui.label(tr("silence-threshold"));
                },
                |ui| {
                    let response = ui.add(
                        DragValue::new(&mut settings.threshold_db)
                            .range(-120.0..=0.0)
                            .speed(0.5),
                    );
                    crate::ui::widgets::accessible_name(&response, &tr("silence-threshold"));
                },
            );
            crate::ui::direction::cells(
                ui,
                |ui| {
                    ui.label(tr("silence-minimum"));
                },
                |ui| {
                    let response =
                        ui.add(DragValue::new(&mut settings.minimum_ms).range(10..=60_000));
                    crate::ui::widgets::accessible_name(&response, &tr("silence-minimum"));
                },
            );
            crate::ui::direction::cells(
                ui,
                |ui| {
                    ui.label(tr("silence-padding"));
                },
                |ui| {
                    let response =
                        ui.add(DragValue::new(&mut settings.padding_ms).range(0..=10_000));
                    crate::ui::widgets::accessible_name(&response, &tr("silence-padding"));
                },
            );
        });
    update(app, &ctx);
    ui.horizontal_wrapped(|ui| {
        for command in [
            commands::Command::Analyze,
            commands::Command::Cancel,
            commands::Command::Retry,
        ] {
            if command == commands::Command::Retry && !command.enabled(app) {
                continue;
            }
            if ui
                .add_enabled(command.enabled(app), egui::Button::new(command.label()))
                .clicked()
            {
                command.execute(app, &ctx);
            }
        }
    });
    if identity::current(app).is_none() {
        ui.label(tr("silence-selection"));
    }
    match app.silence_review.phase {
        Phase::Pending => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("silence-pending"));
            });
        }
        Phase::Cancelled => {
            ui.label(tr("silence-cancelled"));
        }
        Phase::Failed => {
            ui.label(tr(app.silence_review.error_key));
        }
        Phase::Stale => {
            ui.label(tr("silence-stale"));
        }
        Phase::Ready => {
            if app.silence_review.quantized {
                ui.label(RichText::new(tr("silence-quantized")).small());
            }
            results::show(ui, app);
        }
        Phase::Idle => {}
    }
    cut_panel::show(ui, app);
    composition::panel::show(ui, app);
}
