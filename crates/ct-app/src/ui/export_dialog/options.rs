//! The single-project and batch dialogs edit the same export options.

use super::*;
use crate::export_presets::{AudioCodec, ExportPreset, VideoCodec};
use crate::ui::widgets::accessible_name;
use ct_engine::captions::CaptionExport;
use ct_engine::export::{OutputFit, PassMode};
use ct_media::{Container, RateControl};
mod custom;

fn combo<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    key: &str,
    value: &mut T,
    choices: &[(T, String)],
) -> bool {
    crate::ui::direction::cells(
        ui,
        |ui| {
            ui.label(tr(key));
        },
        |ui| {
            let selected = choices
                .iter()
                .find(|(choice, _)| choice == value)
                .map_or_else(|| tr("export-custom"), |(_, label)| label.clone());
            let mut picked = false;
            let response = egui::ComboBox::from_id_salt(key)
                .selected_text(selected)
                .show_choices(ui, |ui| {
                    for (choice, label) in choices {
                        picked |= ui.selectable_value(value, *choice, label).clicked();
                    }
                });
            accessible_name(&response.response, &tr(key));
            picked
        },
    )
}

pub fn preset_rows(
    ui: &mut egui::Ui,
    o: &mut ExportOptions,
    canvas: Option<[u32; 2]>,
    project_rate: Option<FrameRate>,
    has_markers: bool,
) {
    rows(ui, o, canvas, project_rate, has_markers, false);
}

pub(crate) fn html_rows(
    ui: &mut egui::Ui,
    o: &mut ExportOptions,
    canvas: Option<[u32; 2]>,
    project_rate: Option<FrameRate>,
) {
    rows(ui, o, canvas, project_rate, true, true);
}

fn rows(
    ui: &mut egui::Ui,
    o: &mut ExportOptions,
    canvas: Option<[u32; 2]>,
    project_rate: Option<FrameRate>,
    has_markers: bool,
    html: bool,
) {
    let mut preset = o.preset;
    let picked = combo(
        ui,
        "export-preset",
        &mut preset,
        &ExportPreset::ALL.map(|preset| (preset, tr(preset.label()))),
    );
    if preset != o.preset || (picked && preset == ExportPreset::Custom) {
        o.apply_preset(preset);
    }
    let before = o.clone();
    if o.format == Format::Custom {
        custom::rows(ui, o);
    }
    o.normalize_ui_flags();
    if o.has_video() {
        resolution(ui, o, canvas);
        frame_rate(ui, o, project_rate);
        combo(
            ui,
            "export-fit",
            &mut o.fit,
            &[
                (OutputFit::Contain, tr("export-fit-contain")),
                (OutputFit::Cover, tr("export-fit-cover")),
                (OutputFit::Stretch, tr("export-fit-stretch")),
            ],
        );
    }
    let c = o.encoding();
    if c.video.is_some_and(VideoCodec::has_rate_control) && c.rate.is_none() {
        crate::ui::direction::cells(
            ui,
            |ui| {
                ui.label(tr("export-quality"));
            },
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    for quality in Quality::ALL {
                        ui.radio_value(&mut o.quality, quality, tr(quality.label_id()));
                    }
                });
            },
        );
    }
    if c.video.is_some_and(|codec| !codec.hardware().is_empty()) {
        crate::ui::direction::cells(
            ui,
            |ui| {
                ui.label(tr("export-hardware"));
            },
            |ui| {
                crate::ui::widgets::row_checkbox(ui, &mut o.hardware, &tr("export-hardware"));
            },
        );
    }
    if !html && matches!(c.container, Container::Mp4 | Container::Mov) {
        crate::ui::direction::cells(
            ui,
            |ui| {
                ui.label(tr("export-fast-start"));
            },
            |ui| {
                crate::ui::widgets::row_checkbox(ui, &mut o.fast_start, &tr("export-fast-start"));
            },
        );
    }
    if html
        || (has_markers
            && matches!(
                c.container,
                Container::Mp4 | Container::Mov | Container::Matroska
            ))
    {
        let key = if html {
            "export-html-toc"
        } else {
            "export-chapters"
        };
        crate::ui::direction::cells(
            ui,
            |ui| {
                ui.label(tr(key));
            },
            |ui| {
                crate::ui::widgets::row_checkbox(ui, &mut o.chapters, &tr(key));
            },
        );
    }
    // Offered for every export; what it comes to for this one is said below the
    // options, where the project is known.
    crate::ui::direction::cells(
        ui,
        |ui| {
            ui.label(tr("export-marking"));
        },
        |ui| {
            crate::ui::widgets::row_checkbox(ui, &mut o.mark_synthetic, &tr("export-marking"));
        },
    );
    if !o.has_video() && matches!(o.captions, CaptionExport::Off | CaptionExport::BurnIn) {
        o.captions = CaptionExport::Off;
    }
    if o.has_video() || o.captions != CaptionExport::Off {
        // Explicit incompatible modes stay visible; validation explains the conflict.
        let choices = CaptionExport::ALL
            .into_iter()
            .filter(|mode| {
                !html
                    || matches!(
                        mode,
                        CaptionExport::Off | CaptionExport::BurnIn | CaptionExport::Soft
                    )
                    || *mode == o.captions
            })
            .map(|mode| {
                let key = if html && mode == CaptionExport::Soft {
                    "export-html-captions-soft"
                } else {
                    mode.label()
                };
                (mode, tr(key))
            })
            .collect::<Vec<_>>();
        combo(ui, "export-captions-mode", &mut o.captions, &choices);
        if html && o.captions == CaptionExport::Soft {
            ui.label("");
            ui.add(egui::Label::new(tr("export-html-caption-hint")).wrap());
            ui.end_row();
        }
    }
    if *o != before {
        o.customize();
    }
}
fn resolution(ui: &mut egui::Ui, o: &mut ExportOptions, canvas: Option<[u32; 2]>) {
    crate::ui::direction::cells(
        ui,
        |ui| {
            ui.label(tr("export-size"));
        },
        |ui| {
            let label = |side: Option<u32>| match canvas {
                Some(canvas) => {
                    let [w, h] = output_size(canvas, side);
                    if side.is_none() {
                        format!("{} ({w} × {h})", tr("export-size-project"))
                    } else {
                        format!("{w} × {h}")
                    }
                }
                None => side.map_or_else(
                    || tr("export-size-project"),
                    |side| ct_i18n::tr!("batch-short-side", size = side as i64),
                ),
            };
            let response = egui::ComboBox::from_id_salt("export_size")
                .selected_text(if let Some([w, h]) = o.exact_size {
                    format!("{w} × {h}")
                } else {
                    label(o.short_side)
                })
                .show_choices(ui, |ui| {
                    for side in SHORT_SIDES {
                        if ui
                            .selectable_label(
                                o.exact_size.is_none() && o.short_side == side,
                                label(side),
                            )
                            .clicked()
                        {
                            o.exact_size = None;
                            o.short_side = side;
                        }
                    }
                    if ui
                        .selectable_label(o.exact_size.is_some(), tr("export-custom"))
                        .clicked()
                    {
                        o.exact_size.get_or_insert(canvas.unwrap_or([1920, 1080]));
                        o.short_side = None;
                    }
                });
            accessible_name(&response.response, &tr("export-size"));
        },
    );
    if let Some(size) = &mut o.exact_size {
        for (axis, key) in ["export-width", "export-height"].into_iter().enumerate() {
            crate::ui::direction::cells(
                ui,
                |ui| {
                    ui.label(tr(key));
                },
                |ui| {
                    let response = ui.add(
                        egui::DragValue::new(&mut size[axis])
                            .range(2..=16384)
                            .speed(2),
                    );
                    accessible_name(&response, &tr(key));
                },
            );
        }
    }
}
fn frame_rate(ui: &mut egui::Ui, o: &mut ExportOptions, project_rate: Option<FrameRate>) {
    let id = ui.id().with("export-custom-fps");
    let mut custom = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(false);
    crate::ui::direction::cells(
        ui,
        |ui| {
            ui.label(tr("export-fps"));
        },
        |ui| {
            let label = o.frame_rate.map_or_else(
                || {
                    project_rate.map_or_else(
                        || tr("export-fps-project"),
                        |rate| format!("{} ({})", tr("export-fps-project"), rate.label()),
                    )
                },
                |rate| rate.label(),
            );
            let response = egui::ComboBox::from_id_salt("export_fps")
                .selected_text(label)
                .show_choices(ui, |ui| {
                    if ui
                        .selectable_label(o.frame_rate.is_none(), tr("export-fps-project"))
                        .clicked()
                    {
                        o.frame_rate = None;
                        custom = false;
                    }
                    for rate in FrameRate::PRESETS {
                        if ui
                            .selectable_label(o.frame_rate == Some(rate), rate.label())
                            .clicked()
                        {
                            o.frame_rate = Some(rate);
                            custom = false;
                        }
                    }
                    if ui.selectable_label(custom, tr("export-custom")).clicked() {
                        custom = true;
                        o.frame_rate
                            .get_or_insert(project_rate.unwrap_or(FrameRate::FPS_30));
                    }
                });
            accessible_name(&response.response, &tr("export-fps"));
        },
    );
    if custom && let Some(rate) = &mut o.frame_rate {
        for (value, key) in [
            (&mut rate.num, "export-fps-numerator"),
            (&mut rate.den, "export-fps-denominator"),
        ] {
            crate::ui::direction::cells(
                ui,
                |ui| {
                    ui.label(tr(key));
                },
                |ui| {
                    let response = ui.add(egui::DragValue::new(value).range(1..=240_000));
                    accessible_name(&response, &tr(key));
                },
            );
        }
    }
    ui.data_mut(|data| data.insert_temp(id, custom));
}
