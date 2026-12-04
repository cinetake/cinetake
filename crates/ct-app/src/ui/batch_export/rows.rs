use super::*;
use crate::ui::direction::GridExt as _;
use crate::ui::widgets::ComboBoxExt as _;

pub(super) fn show(ui: &mut egui::Ui, state: &mut State, editable: bool) {
    let mut remove = None;
    let mut swap = None;
    egui::ScrollArea::vertical()
        .max_height(210.0)
        .show(ui, |ui| {
            for (index, row) in state.rows.iter().enumerate() {
                ui.push_id(index, |ui| {
                    ui.horizontal(|ui| {
                        let name = row
                            .item
                            .project
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy();
                        if ui
                            .add_sized(
                                [180.0, ui.spacing().interact_size.y],
                                egui::Button::selectable(
                                    state.selected == Some(index),
                                    name.as_ref(),
                                )
                                .truncate(),
                            )
                            .on_hover_text(row.item.project.display().to_string())
                            .clicked()
                        {
                            state.selected = Some(index);
                        }
                        ui.add_enabled_ui(editable, |ui| {
                            if ui
                                .add_enabled(index > 0, egui::Button::new(tr("batch-up")))
                                .clicked()
                            {
                                swap = Some((index, index - 1));
                            }
                            if ui
                                .add_enabled(
                                    index + 1 < state.rows.len(),
                                    egui::Button::new(tr("batch-down")),
                                )
                                .clicked()
                            {
                                swap = Some((index, index + 1));
                            }
                            if ui.button(tr("batch-remove")).clicked() {
                                remove = Some(index);
                            }
                        });
                        let text = match &row.outcome {
                            Some(Outcome::Completed) => tr("batch-completed"),
                            Some(Outcome::Cancelled) => tr("batch-cancelled"),
                            Some(Outcome::Failed(_)) => tr("batch-failed"),
                            None if row.running => tr("batch-running"),
                            None => tr("batch-pending"),
                        };
                        ui.label(text);
                    });
                    ui.add(
                        egui::Label::new(
                            RichText::new(row.item.output.display().to_string()).small(),
                        )
                        .truncate(),
                    )
                    .on_hover_text(row.item.output.display().to_string());
                    if let Some(outlook) = &row.marking {
                        for said in outlook.said() {
                            ui.label(outlook.words(said));
                        }
                    }
                    if row.caption_animation_omitted {
                        ui.label(RichText::new(tr(crate::caption_notices::KEY)).small());
                    }
                    if let Some(Outcome::Failed(error)) = &row.outcome {
                        ui.colored_label(crate::theme::brand::RECORD, error_text(error));
                    }
                    if row.running {
                        crate::ui::export_dialog::delivery_progress(ui, row.progress);
                    }
                    ui.separator();
                });
            }
        });
    if let Some(index) = remove {
        state.rows.remove(index);
        state.selected = if state.rows.is_empty() {
            None
        } else {
            Some(index.min(state.rows.len() - 1))
        };
    }
    if let Some((from, to)) = swap {
        state.rows.swap(from, to);
        state.selected = Some(to);
    }
}

pub(super) fn settings(ui: &mut egui::Ui, item: &mut Item) {
    let height = (ui.ctx().content_rect().height() - 420.0).clamp(140.0, 350.0);
    egui::ScrollArea::vertical()
        .id_salt("batch-settings-scroll")
        // A centered auto-sized modal must not feed its previous height back into
        // this viewport and move the queue buttons while a click is in progress.
        .min_scrolled_height(height)
        .max_height(height)
        .show(ui, |ui| {
            Grid::new("batch-preset")
                .num_columns(2)
                .spacing([16.0, 6.0])
                .show_in_direction(ui, |ui| {
                    crate::ui::export_dialog::delivery_row(
                        ui,
                        &mut item.delivery,
                        &mut item.output,
                        &item.options,
                    );
                    crate::ui::direction::cells(
                        ui,
                        |ui| {
                            ui.label(tr("export-format"));
                        },
                        |ui| {
                            let before = item.options.format;
                            let before_encoding = item.options.encoding();
                            egui::ComboBox::from_id_salt("batch-format")
                                .selected_text(tr(before.label_id()))
                                .show_choices(ui, |ui| {
                                    for format in Format::ALL {
                                        ui.selectable_value(
                                            &mut item.options.format,
                                            format,
                                            tr(format.label_id()),
                                        );
                                    }
                                });
                            if before != item.options.format {
                                item.options.preset = crate::export_presets::ExportPreset::Custom;
                                if item.options.format == Format::Custom {
                                    item.options.custom = before_encoding;
                                }
                                item.output
                                    .set_extension(item.delivery.extension(&item.options));
                            }
                        },
                    );
                    crate::ui::direction::cells(
                        ui,
                        |ui| {
                            ui.label(tr("export-file"));
                        },
                        |ui| {
                            ui.horizontal(|ui| {
                                let mut name = item
                                    .output
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into_owned();
                                let response = ui.text_edit_singleline(&mut name);
                                crate::ui::widgets::accessible_name(
                                    &response,
                                    &tr("batch-output-name"),
                                );
                                if response.changed()
                                    && !name.is_empty()
                                    && !name.contains(['/', '\\', ':'])
                                    && name != "."
                                    && name != ".."
                                {
                                    item.output.set_file_name(name);
                                }
                            });
                        },
                    );
                    let extension = item.options.extension();
                    if item.delivery.is_web_package() {
                        crate::ui::export_dialog::html_rows(ui, &mut item.options, None, None);
                    } else {
                        crate::ui::export_dialog::preset_rows(
                            ui,
                            &mut item.options,
                            None,
                            None,
                            true,
                        );
                    }
                    if item.options.extension() != extension {
                        item.output
                            .set_extension(item.delivery.extension(&item.options));
                    }
                });
            if item.delivery.is_web_package() {
                ui.label(RichText::new(tr("export-html-profile")).small());
                if item.delivery == crate::export_delivery::Delivery::Scorm12 {
                    ui.label(RichText::new(tr("export-scorm-profile")).small());
                    ui.label(RichText::new(tr("html-scorm-help")).small());
                }
                if let Err(error) = crate::html_export::validate_options(&item.options) {
                    ui.colored_label(crate::theme::brand::RECORD, error.localized());
                }
            }
        });
}
