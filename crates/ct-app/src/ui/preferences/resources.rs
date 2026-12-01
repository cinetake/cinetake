use crate::settings::{PerformancePreferences, PreferencePaths, PreviewQuality, Settings};
use crate::ui::widgets::ComboBoxExt as _;
use crate::ui::widgets::accessible_name;
use ct_i18n::tr;
use egui::Ui;
use std::path::PathBuf;

pub(super) fn paths(ui: &mut Ui, paths: &mut PreferencePaths) {
    for (key, value, fallback) in [
        (
            "prefs-recordings-folder",
            &mut paths.recordings,
            Settings::default().recordings_dir(),
        ),
        (
            "prefs-cache-folder",
            &mut paths.media_cache,
            Settings::default().media_cache_dir(),
        ),
    ] {
        ui.label(tr(key));
        ui.horizontal(|ui| {
            let mut text = value
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_default();
            let edit = ui.add(
                egui::TextEdit::singleline(&mut text)
                    .hint_text(fallback.display().to_string())
                    .desired_width(450.0),
            );
            accessible_name(&edit, &tr(key));
            if edit.changed() {
                *value = (!text.trim().is_empty()).then(|| PathBuf::from(text.trim()));
            }
            let browse = ui.button(tr("prefs-browse"));
            accessible_name(
                &browse,
                &ct_i18n::tr!("prefs-browse-folder", folder = tr(key)),
            );
            if browse.clicked()
                && let Some(folder) = rfd::FileDialog::new()
                    .set_directory(value.as_ref().unwrap_or(&fallback))
                    .pick_folder()
            {
                *value = Some(folder);
            }
        });
    }
    ui.label(tr("prefs-folder-default"));
}

pub(super) fn performance(ui: &mut Ui, settings: &mut PerformancePreferences) {
    ui.label(tr("prefs-preview-quality"));
    let label = |quality| {
        tr(match quality {
            PreviewQuality::Full => "prefs-quality-full",
            PreviewQuality::Half => "prefs-quality-half",
            PreviewQuality::Quarter => "prefs-quality-quarter",
        })
    };
    let response = egui::ComboBox::from_id_salt("prefs_quality")
        .selected_text(label(settings.preview_quality))
        .show_choices(ui, |ui| {
            for quality in [
                PreviewQuality::Full,
                PreviewQuality::Half,
                PreviewQuality::Quarter,
            ] {
                ui.selectable_value(&mut settings.preview_quality, quality, label(quality));
            }
        });
    accessible_name(&response.response, &tr("prefs-preview-quality"));
    ui.label(tr("prefs-preview-help"));
    ui.checkbox(&mut settings.filmstrips, tr("prefs-filmstrips"));
    ui.horizontal(|ui| {
        ui.label(tr("prefs-cache-limit"));
        let response = ui.add(egui::DragValue::new(&mut settings.cache_limit_mib).range(0..=8192));
        accessible_name(&response, &tr("prefs-cache-limit"));
    });
    ui.label(tr("prefs-cache-help"));
    ui.checkbox(&mut settings.auto_preview_proxies, tr("prefs-auto-proxies"));
    ui.label(tr("prefs-auto-proxies-help"));
}
