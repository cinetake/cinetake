//! Project-wide annotation palette/font editing with a draft and one Apply command.

use crate::ui::direction::GridExt as _;
use crate::ui::direction::ShowMirrored as _;
use crate::ui::widgets::ComboBoxExt as _;
use ct_i18n::tr;
use ct_model::project_theme::{ProjectTheme, ThemePreset};
use ct_model::{Annotation, ClipSource, EditError};
use egui::{ColorImage, RichText, TextureHandle, TextureOptions, Ui};

use crate::app::EditorApp;
use crate::ui::widgets::{accessible_name, color_button};

#[derive(Default)]
pub struct ThemeState {
    pub open: bool,
    pub draft: ProjectTheme,
    preview: Option<((u64, u32), TextureHandle)>,
}

pub fn open(app: &mut EditorApp) {
    app.finish_live_edit();
    app.state.project_theme = ThemeState {
        open: true,
        draft: app.root_project().theme.clone().unwrap_or_default(),
        preview: None,
    };
}

pub fn show(ui: &mut Ui, app: &mut EditorApp) {
    if !app.state.project_theme.open {
        return;
    }
    let mut state = std::mem::take(&mut app.state.project_theme);
    let mut open = state.open;
    let mut apply = false;
    let mut stop = false;
    let mut cancel = false;
    let active = app.root_project().theme.is_some();
    let count = app
        .root_project()
        .timeline
        .clips_recursive()
        .iter()
        .filter(|c| matches!(c.source, ClipSource::Annotation(_)))
        .count();
    egui::Window::new(tr("project-theme-title"))
        .id(egui::Id::new("project_theme"))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .default_width(440.0)
        .show_mirrored(ui.ctx(), |ui| {
            ui.label(tr("project-theme-description"));
            ui.label(ct_i18n::tr!("project-theme-count", count = count as i64));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(tr("project-theme-presets"));
                for preset in ThemePreset::ALL {
                    if ui
                        .selectable_label(state.draft == preset.theme(), tr(preset.label()))
                        .clicked()
                    {
                        state.draft = preset.theme();
                    }
                }
            });
            ui.separator();
            egui::Grid::new("project_theme_fields")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show_in_direction(ui, |ui| {
                    for (name, color) in [
                        ("project-theme-fill", &mut state.draft.palette.fill),
                        ("project-theme-text", &mut state.draft.palette.text),
                        ("project-theme-stroke", &mut state.draft.palette.stroke),
                        ("project-theme-shadow", &mut state.draft.palette.shadow),
                    ] {
                        let name = tr(name);
                        ui.label(&name);
                        color_button(ui, color, &name);
                        ui.end_row();
                    }
                    crate::ui::direction::cells(
                        ui,
                        |ui| {
                            ui.label(tr("project-theme-font"));
                        },
                        |ui| {
                            let response = ui.add(
                                egui::TextEdit::singleline(&mut state.draft.font)
                                    .desired_width(260.0),
                            );
                            accessible_name(&response, &tr("project-theme-font"));
                        },
                    );
                    crate::ui::direction::cells(
                        ui,
                        |ui| {
                            ui.label(tr("project-theme-installed-fonts"));
                        },
                        |ui| {
                            let response = egui::ComboBox::from_id_salt("project_theme_fonts")
                                .selected_text(tr("project-theme-choose-font"))
                                .height(240.0)
                                .show_choices(ui, |ui| {
                                    for font in app
                                        .state
                                        .font_families
                                        .get_or_insert_with(ct_draw::font_families)
                                        .iter()
                                    {
                                        if ui
                                            .selectable_label(state.draft.font == *font, font)
                                            .clicked()
                                        {
                                            state.draft.font = font.clone();
                                        }
                                    }
                                })
                                .response;
                            accessible_name(&response, &tr("project-theme-installed-fonts"));
                        },
                    );
                });
            ui.label(RichText::new(tr("project-theme-font-hint")).small());
            preview(ui, &mut state);
            let valid = state.draft.validate().is_ok();
            if !valid {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    tr("project-theme-invalid-font"),
                );
            }
            ui.separator();
            ui.horizontal(|ui| {
                apply = ui
                    .add_enabled(valid, egui::Button::new(tr("project-theme-apply")))
                    .clicked();
                stop = ui
                    .add_enabled(active, egui::Button::new(tr("project-theme-stop")))
                    .on_hover_text(tr("project-theme-stop-hint"))
                    .clicked();
                cancel = ui.button(tr("project-theme-cancel")).clicked();
            });
        });
    state.open = open && !cancel;
    if apply {
        let theme = state.draft.clone();
        if let Some(count) = app.edit_root(&tr("project-theme-apply"), |project| {
            project
                .apply_theme(theme)
                .map_err(|_| EditError::InvalidTime)
        }) {
            app.notify(
                ct_i18n::tr!("project-theme-applied", count = count as i64),
                false,
            );
            state.open = false;
        }
    }
    if stop
        && app
            .edit_root(&tr("project-theme-stop"), |project| {
                project.theme = None;
                Ok(())
            })
            .is_some()
    {
        state.open = false;
    }
    app.state.project_theme = state;
}

fn preview(ui: &mut Ui, state: &mut ThemeState) {
    let mut annotation = Annotation::text(tr("project-theme-sample"));
    annotation.size = [380.0, 100.0];
    annotation.style.fill = Some(state.draft.palette.fill);
    annotation.style.stroke = Some(ct_model::annotation::Stroke {
        color: state.draft.palette.stroke,
        width: 3.0,
        dashed: false,
    });
    annotation.style.shadow = Some(Default::default());
    if let Some(text) = &mut annotation.text {
        text.size = 32.0;
    }
    state.draft.apply_to_annotation(&mut annotation);
    let key = (
        annotation.fingerprint(),
        ui.ctx().pixels_per_point().to_bits(),
    );
    if state
        .preview
        .as_ref()
        .is_none_or(|(previous, _)| *previous != key)
    {
        state.preview =
            ct_draw::rasterize(&annotation, ui.ctx().pixels_per_point()).map(|raster| {
                let image = ColorImage::from_rgba_premultiplied(
                    [raster.width as usize, raster.height as usize],
                    &raster.rgba,
                );
                (
                    key,
                    ui.ctx()
                        .load_texture("project-theme-preview", image, TextureOptions::LINEAR),
                )
            });
    }
    if let Some((_, texture)) = &state.preview {
        let response = ui
            .image((
                texture.id(),
                texture.size_vec2() / ui.ctx().pixels_per_point(),
            ))
            .on_hover_text(tr("project-theme-preview"));
        accessible_name(&response, &tr("project-theme-preview"));
    }
}
