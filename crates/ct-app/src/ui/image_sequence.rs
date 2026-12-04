use crate::app::EditorApp;
use crate::image_sequence_import::{self as import, valid_rate};
use crate::ui::direction::GridExt as _;
use crate::ui::direction::ShowMirrored as _;
use crate::ui::widgets::ComboBoxExt as _;
use crate::ui::widgets::accessible_name;
use ct_i18n::tr;
use ct_model::FrameRate;
use egui::{ComboBox, DragValue};

pub fn show(ctx: &egui::Context, app: &mut EditorApp) {
    let busy = app.state.image_sequence.is_busy();
    let progress = app.state.image_sequence.progress();
    let Some(draft) = &mut app.state.image_sequence.draft else {
        return;
    };
    let (mut first, mut folder, mut start, mut cancel) = (None, None, false, false);
    let modal = egui::Modal::new(egui::Id::new("image-sequence-import")).show_mirrored(ctx, |ui| {
        ui.set_width(520.0);
        ui.heading(tr("sequence-title"));
        ui.label(tr("sequence-description"));
        ui.add_space(8.0);
        ui.add_enabled_ui(!busy, |ui| {
            if ui.button(tr("sequence-choose-first")).clicked() {
                first = rfd::FileDialog::new()
                    .set_title(tr("sequence-choose-first"))
                    .add_filter(
                        tr("sequence-image-files"),
                        &[
                            "png", "jpg", "jpeg", "bmp", "webp", "tif", "tiff", "tga", "avif",
                        ],
                    )
                    .add_filter(tr("dialog-filter-all"), &["*"])
                    .pick_file();
            }
            if !draft.first.as_os_str().is_empty() {
                ui.label(draft.first.display().to_string());
            }
            if let Some(plan) = &draft.plan {
                ui.label(ct_i18n::tr!(
                    "sequence-summary",
                    count = plan.frames.len() as i64,
                    first = plan.first_number.to_string(),
                    last = plan.last_number.to_string()
                ));
            }
            egui::Grid::new("sequence-fields")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show_in_direction(ui, |ui| {
                    crate::ui::direction::cells(
                        ui,
                        |ui| {
                            ui.label(tr("sequence-name"));
                        },
                        |ui| {
                            let response = ui.text_edit_singleline(&mut draft.name);
                            accessible_name(&response, &tr("sequence-name"));
                        },
                    );
                    crate::ui::direction::cells(
                        ui,
                        |ui| {
                            ui.label(tr("sequence-rate"));
                        },
                        |ui| {
                            let response = ComboBox::from_id_salt("sequence-rate")
                                .selected_text(draft.frame_rate.label())
                                .show_choices(ui, |ui| {
                                    for rate in FrameRate::PRESETS {
                                        ui.selectable_value(
                                            &mut draft.frame_rate,
                                            rate,
                                            rate.label(),
                                        );
                                    }
                                })
                                .response;
                            accessible_name(&response, &tr("sequence-rate"));
                        },
                    );
                    for (key, value) in [
                        ("sequence-rate-num", &mut draft.frame_rate.num),
                        ("sequence-rate-den", &mut draft.frame_rate.den),
                    ] {
                        crate::ui::direction::cells(
                            ui,
                            |ui| {
                                ui.label(tr(key));
                            },
                            |ui| {
                                let response = ui.add(
                                    DragValue::new(value)
                                        .range(1..=i32::MAX as u32)
                                        .clamp_existing_to_range(false),
                                );
                                accessible_name(&response, &tr(key));
                            },
                        );
                    }
                });
            if !valid_rate(draft.frame_rate) {
                ui.colored_label(ui.visuals().error_fg_color, tr("sequence-error-rate"));
            }
            ui.add_space(6.0);
            ui.label(tr("sequence-storage"));
            ui.label(draft.output_dir.display().to_string());
            if ui.button(tr("sequence-choose-folder")).clicked() {
                folder = rfd::FileDialog::new()
                    .set_directory(&draft.output_dir)
                    .pick_folder();
            }
        });
        if let Some(error) = &draft.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        if let Some((done, total)) = progress {
            if total == 0 {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr("sequence-scanning"));
                });
            } else {
                ui.add(
                    egui::ProgressBar::new(done as f32 / total as f32).text(ct_i18n::tr!(
                        "sequence-progress",
                        done = done as i64,
                        total = total as i64
                    )),
                );
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        ui.separator();
        ui.horizontal(|ui| {
            start = ui
                .add_enabled(
                    !busy && draft.valid(),
                    egui::Button::new(tr("sequence-import")),
                )
                .clicked();
            cancel = ui.button(tr("sequence-cancel")).clicked();
        });
    });
    if let Some(folder) = folder {
        app.state.image_sequence.draft.as_mut().unwrap().output_dir = folder;
    }
    if let Some(first) = first {
        import::choose_first(ctx, app, first);
    }
    if start {
        import::start(ctx, app);
    }
    if cancel || modal.should_close() {
        app.state.image_sequence.cancel();
    }
}
