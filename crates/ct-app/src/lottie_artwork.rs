//! Explicit embedded Lottie JSON/package import and per-layer solid paint overrides.
use std::{path::Path, sync::Arc};

use ct_i18n::tr;
use ct_model::lottie::LottieArtwork;
use ct_model::{ClipId, ClipSource};
use egui::{RichText, Ui};

use crate::app::EditorApp;
use crate::embedded_artwork::{self, PaintTarget, Source};

mod package;

pub fn enabled(app: &EditorApp) -> bool {
    embedded_artwork::enabled(app)
}

pub fn import_dialog(app: &mut EditorApp) {
    if !enabled(app) {
        return;
    }
    if let Some(path) = rfd::FileDialog::new()
        .set_title(tr("lottie-import-title"))
        .add_filter(ct_brand::APP_NAME, &["json", "lottie"])
        .pick_file()
    {
        import_file(app, &path);
    }
}

/// The selected JSON or supported package is parsed before allocating a clip or
/// changing history. Packages never extract files or change playback settings.
pub fn import_file(app: &mut EditorApp, path: &Path) -> Option<ClipId> {
    if !enabled(app) {
        app.notify(tr("lottie-import-unavailable"), true);
        return None;
    }
    let input = if path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("lottie"))
    {
        package::read_file(path)
    } else {
        embedded_artwork::read(
            path,
            "lottie-artwork",
            "lottie-import-read-error",
            "lottie-import-size-limit",
        )
    };
    let parsed = input.and_then(|(name, bytes)| {
        ct_draw::lottie_import::parse_lottie(&name, &bytes)
            .map_err(|details| ct_i18n::tr!("lottie-import-invalid", details = details))
    });
    let artwork = match parsed {
        Ok(artwork) => artwork,
        Err(message) => {
            app.notify(message, true);
            return None;
        }
    };
    let duration = artwork.duration();
    embedded_artwork::insert(
        app,
        ClipSource::Lottie(Arc::new(artwork)),
        duration,
        Some(duration),
        "Import Lottie animation",
        "lottie-import-time-limit",
    )
}

pub fn properties(ui: &mut Ui, app: &mut EditorApp, id: ClipId, artwork: &Arc<LottieArtwork>) {
    ui.add_space(10.0);
    ui.label(RichText::new(tr("lottie-colors")).strong());
    ui.label(RichText::new(tr("svg-colors-help")).small());
    ui.label(RichText::new(tr("lottie-import-help")).small());
    if artwork.uses_paint_animation() {
        ui.label(RichText::new(tr("lottie-animated-paints-help")).small());
    }
    ui.separator();
    for (layer, item) in artwork.layers.iter().enumerate() {
        for (shape, item) in item.shapes.iter().enumerate() {
            for (stroke, present) in [(false, item.fill.is_some()), (true, item.stroke.is_some())] {
                if !present {
                    continue;
                }
                let label = if stroke {
                    ct_i18n::tr!(
                        "lottie-paint-stroke",
                        layer = (layer + 1) as i64,
                        number = (shape + 1) as i64
                    )
                } else {
                    ct_i18n::tr!(
                        "lottie-paint-fill",
                        layer = (layer + 1) as i64,
                        number = (shape + 1) as i64
                    )
                };
                ui.push_id(("lottie-paint", layer, shape, stroke), |ui| {
                    embedded_artwork::paint_row(
                        ui,
                        app,
                        id,
                        PaintTarget {
                            source: Source::Lottie(artwork),
                            layer,
                            shape,
                            stroke,
                        },
                        &label,
                    );
                });
            }
        }
    }
}
