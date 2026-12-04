//! Canvas dimensions and exact frame rate, edited as a cancellable project draft.

use crate::ui::direction::GridExt as _;
use crate::ui::direction::ShowMirrored as _;
use crate::ui::widgets::ComboBoxExt as _;
use ct_i18n::tr;
use ct_model::FrameRate;
use egui::{ComboBox, DragValue, Ui};

use crate::app::EditorApp;
use crate::project_format::{CanvasPreset, FormatDraft, MAX_DIMENSION, MAX_RATE_COMPONENT};
use crate::ui::widgets::accessible_name;

pub fn show(ui: &mut Ui, app: &mut EditorApp) {
    let Some(mut draft) = app.state.project_format.draft.take() else {
        return;
    };
    let monitor_size = app.window_observation.monitor_size(ui.ctx());
    let mut open = true;
    let mut apply = false;
    let mut cancel = false;
    let modal = egui::Modal::new(egui::Id::new("project_format")).show_mirrored(ui.ctx(), |ui| {
        ui.set_width(460.0);
        ui.heading(tr("project-format-title"));
        ui.label(tr("project-format-description"));
        ui.add_space(8.0);
        egui::Grid::new("project_format_fields")
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show_in_direction(ui, |ui| {
                canvas(ui, &mut draft, monitor_size);
                rate(ui, &mut draft);
            });
        ui.add_space(8.0);
        ui.label(tr("project-format-timing-hint"));
        if let Err(error) = draft.validate() {
            ui.colored_label(ui.visuals().error_fg_color, tr(error.label()));
        }
        ui.separator();
        ui.horizontal(|ui| {
            apply = ui
                .add_enabled(
                    draft.validate().is_ok(),
                    egui::Button::new(tr("project-format-apply")),
                )
                .clicked();
            cancel = ui.button(tr("project-format-cancel")).clicked();
        });
    });
    if apply
        && app
            .edit_root(&tr("project-format-apply"), |p| draft.apply(p))
            .is_some()
    {
        open = false;
    }
    app.state.project_format.draft = (open && !cancel && !modal.should_close()).then_some(draft);
}

fn canvas(ui: &mut Ui, draft: &mut FormatDraft, monitor_size: Option<[u32; 2]>) {
    crate::ui::direction::cells(
        ui,
        |ui| {
            ui.label(tr("project-format-preset"));
        },
        |ui| {
            let preset = CanvasPreset::for_canvas(draft.canvas);
            let response = ComboBox::from_id_salt("project_format_preset")
                .selected_text(
                    preset.map_or_else(|| tr("project-format-custom"), |p| tr(p.label())),
                )
                .width(270.0)
                .show_choices(ui, |ui| {
                    for p in CanvasPreset::ALL {
                        if ui
                            .selectable_label(preset == Some(p), tr(p.label()))
                            .clicked()
                        {
                            draft.canvas = p.canvas();
                        }
                    }
                })
                .response;
            accessible_name(&response, &tr("project-format-preset"));
        },
    );
    ui.label("");
    monitor_button(ui, draft, monitor_size);
    ui.end_row();
    dimension(ui, "project-format-width", &mut draft.canvas[0]);
    dimension(ui, "project-format-height", &mut draft.canvas[1]);
}

fn monitor_button(ui: &mut Ui, draft: &mut FormatDraft, size: Option<[u32; 2]>) {
    let hint = size.map_or_else(
        || tr("project-format-monitor-unavailable"),
        |[width, height]| {
            ct_i18n::tr!(
                "project-format-monitor-hint",
                width = i64::from(width),
                height = i64::from(height)
            )
        },
    );
    if ui
        .add_enabled(
            size.is_some(),
            egui::Button::new(tr("project-format-use-monitor")),
        )
        .on_hover_text(&hint)
        .on_disabled_hover_text(&hint)
        .clicked()
        && let Some(size) = size
    {
        // Keep the reported resolution exact; existing validation controls Apply.
        draft.canvas = size;
    }
}

fn dimension(ui: &mut Ui, key: &str, value: &mut u32) {
    let label = tr(key);
    ui.label(&label);
    let response = ui.add(
        DragValue::new(value)
            .range(2..=MAX_DIMENSION)
            .clamp_existing_to_range(false)
            .speed(1),
    );
    accessible_name(&response, &label);
    ui.end_row();
}

fn rate(ui: &mut Ui, draft: &mut FormatDraft) {
    crate::ui::direction::cells(
        ui,
        |ui| {
            ui.label(tr("project-format-frame-rate"));
        },
        |ui| {
            let response = ComboBox::from_id_salt("project_format_rate")
                .selected_text(draft.frame_rate.label())
                .show_choices(ui, |ui| {
                    for rate in FrameRate::PRESETS {
                        ui.selectable_value(&mut draft.frame_rate, rate, rate.label());
                    }
                })
                .response;
            accessible_name(&response, &tr("project-format-frame-rate"));
        },
    );
    for (key, component) in [
        ("project-format-rate-numerator", &mut draft.frame_rate.num),
        ("project-format-rate-denominator", &mut draft.frame_rate.den),
    ] {
        let label = tr(key);
        ui.label(&label);
        let response = ui.add(
            DragValue::new(component)
                .range(1..=MAX_RATE_COMPONENT)
                .clamp_existing_to_range(false)
                .speed(1),
        );
        accessible_name(&response, &label);
        ui.end_row();
    }
}

#[cfg(test)]
#[path = "project_format/monitor_tests.rs"]
mod monitor_tests;
