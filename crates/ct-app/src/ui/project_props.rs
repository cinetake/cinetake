//! Project settings in the properties panel, shown while nothing is selected: the
//! canvas, its background color and the watermark.

use crate::ui::direction::GridExt as _;
use crate::ui::widgets::ComboBoxExt as _;
use std::path::PathBuf;

use ct_engine::watermark::WatermarkError;
use ct_i18n::tr;
use ct_model::project::{Anchor, Watermark};
use ct_model::{EditResult, Project};
use egui::{ComboBox, DragValue, Grid, RichText, ScrollArea, Slider, Ui};
use egui_phosphor::regular as icon;

use crate::app::EditorApp;
use crate::theme::{Palette, brand};
pub mod commands;

/// Picture formats offered for the watermark (everything FFmpeg decodes works).
const IMAGE_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "bmp", "webp", "tif", "tiff", "tga", "gif", "avif",
];

fn anchor_label(anchor: Anchor) -> &'static str {
    match anchor {
        Anchor::TopLeft => "anchor-top-left",
        Anchor::TopRight => "anchor-top-right",
        Anchor::BottomLeft => "anchor-bottom-left",
        Anchor::BottomRight => "anchor-bottom-right",
        Anchor::Center => "anchor-center",
    }
}

fn section(ui: &mut Ui, glyph: &str, label: &str) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(glyph).color(Palette::of(ui).accent));
        ui.label(RichText::new(tr(label)).strong());
    });
    ui.separator();
}

fn weak(ui: &mut Ui, label: &str, palette: &Palette) {
    ui.label(RichText::new(tr(label)).color(palette.text_weak));
}

/// Changes the project settings (`live`: part of a drag or color pick).
fn change(
    app: &mut EditorApp,
    live: bool,
    label: &str,
    f: impl FnOnce(&mut Project) -> EditResult<()>,
) {
    if live {
        app.edit_project_live(label, f);
    } else {
        app.finish_live_edit();
        app.edit(label, f);
    }
}

/// Changes the watermark, if there is one.
fn change_watermark(app: &mut EditorApp, live: bool, f: impl FnOnce(&mut Watermark)) {
    let change = |p: &mut Project| {
        if let Some(w) = &mut p.settings.watermark {
            f(w);
        }
        Ok(())
    };
    if live {
        app.edit_root_project_live("Watermark", change);
    } else {
        app.edit_root("Watermark", change);
    }
}

fn pick_image() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(tr("prop-watermark"))
        .add_filter(tr("dialog-filter-images"), IMAGE_EXTENSIONS)
        .add_filter(tr("dialog-filter-all"), &["*"])
        .pick_file()
}

pub fn show(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    ui.label(
        RichText::new(tr("panel-properties-empty"))
            .small()
            .color(palette.text_weak),
    );
    ScrollArea::vertical().show(ui, |ui| {
        section(ui, icon::FRAME_CORNERS, "prop-project");
        canvas(ui, app, palette);
        section(ui, icon::STAMP, "prop-watermark");
        watermark(ui, app, palette);
    });
}

fn canvas(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    let settings = app.project().settings.clone();
    Grid::new("project_canvas")
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show_in_direction(ui, |ui| {
            // Right to left, the labels take the right column.
            use crate::ui::direction::cells;
            let [w, h] = settings.canvas;
            cells(
                ui,
                |ui| weak(ui, "prop-canvas", palette),
                |ui| {
                    ui.label(RichText::new(format!("{w} × {h}")).monospace());
                },
            );
            cells(
                ui,
                |ui| weak(ui, "prop-frame-rate", palette),
                |ui| {
                    ui.label(
                        RichText::new(format!("{} fps", settings.frame_rate.label())).monospace(),
                    );
                },
            );
            let mut color = settings.background;
            let changed = cells(
                ui,
                |ui| weak(ui, "prop-canvas-color", palette),
                |ui| {
                    crate::ui::widgets::color_button(ui, &mut color, &tr("prop-canvas-color"))
                        .changed()
                },
            );
            if changed {
                change(app, true, "Canvas color", |p| {
                    p.settings.background = color;
                    Ok(())
                });
            }
        });
    if ui.button(tr("project-format-title")).clicked() {
        crate::project_format::open(app);
    }
}

fn watermark(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    let Some(wm) = app.root_project().settings.watermark.clone() else {
        if ui
            .button(format!("{}  {}", icon::IMAGE, tr("watermark-add")))
            .clicked()
        {
            commands::Command::Add.execute(app);
        }
        return;
    };
    Grid::new("project_watermark")
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show_in_direction(ui, |ui| {
            weak(ui, "watermark-show", palette);
            let mut enabled = wm.enabled;
            if crate::ui::widgets::row_checkbox(ui, &mut enabled, &tr("watermark-show")).changed() {
                (if enabled {
                    commands::Command::Show
                } else {
                    commands::Command::Hide
                })
                .execute(app);
            }
            ui.end_row();

            weak(ui, "watermark-image", palette);
            ui.horizontal(|ui| {
                let name = wm
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                ui.add(egui::Label::new(name).truncate())
                    .on_hover_text(wm.path.display().to_string());
                if ui.button(tr("watermark-choose")).clicked() {
                    commands::Command::Choose.execute(app);
                }
            });
            ui.end_row();

            weak(ui, "watermark-position", palette);
            let mut picked = None;
            ComboBox::from_id_salt("watermark_anchor")
                .selected_text(tr(anchor_label(wm.anchor)))
                .show_choices(ui, |ui| {
                    for anchor in Anchor::ALL {
                        if ui
                            .selectable_label(anchor == wm.anchor, tr(anchor_label(anchor)))
                            .clicked()
                        {
                            picked = Some(anchor);
                        }
                    }
                });
            if let Some(anchor) = picked
                && anchor != wm.anchor
            {
                commands::Command::Anchor(anchor).execute(app);
            }
            ui.end_row();

            weak(ui, "prop-size", palette);
            let mut size = wm.size * 100.0;
            if ui
                .add(
                    Slider::new(&mut size, 2.0..=60.0)
                        .suffix(" %")
                        .max_decimals(1),
                )
                .changed()
            {
                change_watermark(app, true, |w| w.size = size / 100.0);
            }
            ui.end_row();

            weak(ui, "prop-opacity", palette);
            let mut opacity = wm.opacity * 100.0;
            if ui
                .add(
                    Slider::new(&mut opacity, 0.0..=100.0)
                        .suffix(" %")
                        .max_decimals(0),
                )
                .changed()
            {
                change_watermark(app, true, |w| w.opacity = opacity / 100.0);
            }
            ui.end_row();

            weak(ui, "watermark-margin", palette);
            let mut margin = wm.margin;
            if ui
                .add(
                    DragValue::new(&mut margin)
                        .range(0.0..=1000.0)
                        .speed(0.5)
                        .suffix(" px"),
                )
                .changed()
            {
                change_watermark(app, true, |w| w.margin = margin);
            }
            ui.end_row();
        });
    // The renderer skips a picture it cannot find or decode; say so here.
    if !wm.path.as_os_str().is_empty()
        && let Err(err) = app.scene_cache.watermark.status(&wm.path)
    {
        let (text, detail) = match err {
            WatermarkError::NotFound => (tr("watermark-missing"), None),
            WatermarkError::Unreadable(detail) => (tr("watermark-unreadable"), Some(detail)),
        };
        ui.add_space(4.0);
        let label =
            ui.label(RichText::new(format!("{}  {text}", icon::WARNING)).color(brand::RECORD));
        if let Some(detail) = detail {
            label.on_hover_text(detail);
        }
    }
    ui.add_space(6.0);
    if ui
        .button(format!("{}  {}", icon::TRASH, tr("watermark-remove")))
        .clicked()
    {
        commands::Command::Remove.execute(app);
    }
}
