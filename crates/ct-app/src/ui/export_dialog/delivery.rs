//! Delivery controls and phase-aware progress; no project edits occur here.

use super::*;

pub(crate) fn row(
    ui: &mut egui::Ui,
    delivery: &mut Delivery,
    path: &mut PathBuf,
    options: &ExportOptions,
) {
    crate::ui::direction::cells(
        ui,
        |ui| {
            ui.label(tr("export-delivery"));
        },
        |ui| {
            let before = *delivery;
            let response = egui::ComboBox::from_id_salt("export_delivery")
                .width(300.0)
                .selected_text(tr(delivery.label()))
                .show_choices(ui, |ui| {
                    for value in Delivery::ALL {
                        ui.selectable_value(delivery, value, tr(value.label()));
                    }
                });
            crate::ui::widgets::accessible_name(&response.response, &tr("export-delivery"));
            if *delivery != before {
                path.set_extension(delivery.extension(options));
            }
        },
    );
}

pub(crate) fn progress(ui: &mut egui::Ui, progress: Option<Progress>) {
    match progress {
        None => {
            ui.spinner();
        }
        Some(Progress::Rendering(p)) => {
            ui.add(
                ProgressBar::new(p.fraction())
                    .show_percentage()
                    .animate(true),
            );
            let remaining = p
                .remaining()
                .map(format_duration)
                .unwrap_or_else(|| "…".into());
            ui.label(ct_i18n::tr!(
                "export-progress",
                done = p.done as i64,
                total = p.total as i64,
                remaining = remaining
            ));
        }
        Some(Progress::Packaging {
            completed_bytes,
            total_bytes,
        }) => {
            ui.label(tr("export-html-packaging"));
            let fraction = if total_bytes == 0 {
                0.0
            } else {
                completed_bytes as f64 / total_bytes as f64
            };
            ui.add(
                ProgressBar::new(fraction.clamp(0.0, 1.0) as f32)
                    .show_percentage()
                    .animate(true),
            );
        }
        Some(Progress::Publishing) => {
            ui.label(tr("export-html-publishing"));
            ui.spinner();
        }
    }
}
