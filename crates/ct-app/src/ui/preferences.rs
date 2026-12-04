//! Preferences remain a draft until all validation and persistence succeed.

use super::widgets::accessible_name;
use crate::ui::direction::ShowMirrored as _;
use crate::ui::widgets::ComboBoxExt as _;
use crate::{app::EditorApp, preferences::Draft, settings::ThemeChoice};
use ct_i18n::{Language, tr};
use egui::{Context, Id, Modal};
mod recording;
mod resources;
mod shortcuts;

pub fn show(ctx: &Context, app: &mut EditorApp) {
    if !app.state.show_preferences {
        return;
    }
    if app.state.shortcuts.open {
        shortcuts::show(ctx, app);
        return;
    }
    let mut draft = app
        .state
        .preferences
        .draft
        .take()
        .unwrap_or_else(|| Draft::from_settings(&app.settings));
    let busy = app.state.preferences.is_busy();
    let mut apply = false;
    let mut close = false;
    let modal = Modal::new(Id::new("preferences")).show_mirrored(ctx, |ui| {
        ui.set_width(620.0);
        ui.heading(tr("prefs-title"));
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal(|ui| {
                for (index, key) in ["prefs-general", "prefs-recording", "prefs-performance"]
                    .into_iter()
                    .enumerate()
                {
                    ui.selectable_value(&mut app.state.preferences.tab, index, tr(key));
                }
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(440.0)
                .show(ui, |ui| match app.state.preferences.tab {
                    1 => recording::show(
                        ui,
                        &mut draft.recording,
                        app.state
                            .preferences
                            .devices
                            .get_or_insert_with(crate::preferences::Devices::discover),
                    ),
                    2 => resources::performance(ui, &mut draft.performance),
                    _ => {
                        general(ui, &mut draft);
                        ui.separator();
                        resources::paths(ui, &mut draft.paths);
                        ui.separator();
                        if ui.button(tr("shortcut-title")).clicked() {
                            app.state.shortcuts.open = true;
                        }
                    }
                });
        });
        if let Some(error) = &app.state.preferences.error {
            ui.colored_label(egui::Color32::LIGHT_RED, error);
        }
        if busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("prefs-saving"));
            });
        }
        ui.separator();
        ui.horizontal(|ui| {
            apply = ui
                .add_enabled(!busy, egui::Button::new(tr("prefs-apply")))
                .clicked();
            close = ui
                .add_enabled(!busy, egui::Button::new(tr("dialog-cancel")))
                .clicked();
        });
    });
    app.state.preferences.draft = Some(draft);
    if !busy && (close || modal.should_close()) {
        app.state.preferences.cancel();
        app.state.show_preferences = false;
    } else if apply {
        app.apply_preferences(ctx);
    }
}

fn general(ui: &mut egui::Ui, draft: &mut Draft) {
    ui.label(tr("prefs-language"));
    let selected = draft
        .language
        .map(|language| language.native_name().to_owned())
        .unwrap_or_else(|| {
            ct_i18n::tr!(
                "language-system",
                language = Language::detect_system().native_name()
            )
        });
    let combo = egui::ComboBox::from_id_salt("prefs_language")
        .width(260.0)
        .selected_text(selected)
        .show_choices(ui, |ui| {
            ui.selectable_value(
                &mut draft.language,
                None,
                ct_i18n::tr!(
                    "language-system",
                    language = Language::detect_system().native_name()
                ),
            );
            for language in Language::ALL {
                ui.selectable_value(&mut draft.language, Some(language), language.native_name());
            }
        });
    accessible_name(&combo.response, &tr("prefs-language"));
    ui.label(tr("prefs-theme"));
    ui.horizontal(|ui| {
        ui.radio_value(&mut draft.theme, ThemeChoice::Dark, tr("theme-dark"));
        ui.radio_value(&mut draft.theme, ThemeChoice::Light, tr("theme-light"));
        ui.radio_value(&mut draft.theme, ThemeChoice::System, tr("theme-system"));
    });
    #[cfg(windows)]
    ui.add_enabled(
        crate::update_check::configured(),
        egui::Checkbox::new(
            &mut draft.auto_check_updates,
            tr("prefs-auto-check-updates"),
        ),
    )
    .on_disabled_hover_text(tr("updates-unconfigured"));
}
