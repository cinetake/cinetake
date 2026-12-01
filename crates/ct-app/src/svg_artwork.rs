//! Explicit bounded SVG import and independent embedded paint overrides.
use std::{path::Path, sync::Arc};

use ct_i18n::tr;
use ct_model::svg::SvgArtwork;
use ct_model::timeline::DEFAULT_STILL_DURATION;
use ct_model::{ClipId, ClipSource};
use egui::{RichText, Ui};

use crate::app::EditorApp;
use crate::embedded_artwork::{self, PaintTarget, Source};

pub fn enabled(app: &EditorApp) -> bool {
    embedded_artwork::enabled(app)
}

pub fn import_dialog(app: &mut EditorApp) {
    if !enabled(app) {
        return;
    }
    if let Some(path) = rfd::FileDialog::new()
        .set_title(tr("svg-import-title"))
        .add_filter("SVG", &["svg"])
        .pick_file()
    {
        import_file(app, &path);
    }
}

/// Same route for the explicit picker and generated acceptance; source is embedded.
pub fn import_file(app: &mut EditorApp, path: &Path) -> Option<ClipId> {
    if !enabled(app) {
        app.notify(tr("svg-import-unavailable"), true);
        return None;
    }
    let parsed = embedded_artwork::read(
        path,
        "svg-artwork",
        "svg-import-read-error",
        "svg-import-size-limit",
    )
    .and_then(|(name, bytes)| {
        ct_draw::svg_import::parse_svg(&name, &bytes)
            .map_err(|details| ct_i18n::tr!("svg-import-invalid", details = details))
    });
    let artwork = match parsed {
        Ok(artwork) => artwork,
        Err(message) => {
            app.notify(message, true);
            return None;
        }
    };
    embedded_artwork::insert(
        app,
        ClipSource::Svg(Arc::new(artwork)),
        DEFAULT_STILL_DURATION,
        None,
        "Import SVG artwork",
        "svg-import-time-limit",
    )
}

pub fn properties(ui: &mut Ui, app: &mut EditorApp, id: ClipId, artwork: &Arc<SvgArtwork>) {
    ui.add_space(10.0);
    ui.label(RichText::new(tr("svg-colors")).strong());
    ui.label(
        RichText::new(tr(if artwork.uses_gradients() {
            "svg-gradient-help"
        } else {
            "svg-colors-help"
        }))
        .small(),
    );
    ui.separator();
    for (index, shape) in artwork.shapes.iter().enumerate() {
        for (stroke, present) in [
            (false, shape.fill.is_some()),
            (true, shape.stroke.is_some()),
        ] {
            if !present {
                continue;
            }
            let label = if stroke {
                ct_i18n::tr!("svg-paint-stroke", number = (index + 1) as i64)
            } else {
                ct_i18n::tr!("svg-paint-fill", number = (index + 1) as i64)
            };
            ui.push_id(("svg-paint", index, stroke), |ui| {
                let target = PaintTarget {
                    source: Source::Svg(artwork),
                    layer: 0,
                    shape: index,
                    stroke,
                };
                let paint = if stroke {
                    shape.stroke.map(|stroke| stroke.paint)
                } else {
                    shape.fill.map(|fill| fill.paint)
                };
                if let Some(gradient) = paint.and_then(|paint| paint.gradient) {
                    if let Some(gradient) = artwork.gradients.get(gradient) {
                        for stop in 0..gradient.stops().len() {
                            let stop_label = ct_i18n::tr!(
                                "svg-gradient-stop",
                                paint = label.clone(),
                                number = (stop + 1) as i64
                            );
                            ui.push_id(("stop", stop), |ui| {
                                embedded_artwork::gradient_stop_row(
                                    ui,
                                    app,
                                    id,
                                    target,
                                    stop,
                                    &stop_label,
                                );
                            });
                        }
                    }
                } else {
                    embedded_artwork::paint_row(ui, app, id, target, &label);
                }
            });
        }
    }
}
