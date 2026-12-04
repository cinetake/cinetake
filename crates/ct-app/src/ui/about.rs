//! About dialog.

use crate::ui::direction::ShowMirrored as _;
use ct_i18n::tr;
use egui::{Context, Id, Modal, RichText};

use crate::app::EditorApp;
use crate::theme::{Palette, brand};

pub fn show(ctx: &Context, app: &mut EditorApp) {
    if !app.state.show_about {
        return;
    }
    let modal = Modal::new(Id::new("about")).show_mirrored(ctx, |ui| {
        ui.set_width(460.0);
        let palette = Palette::of(ui);
        ui.horizontal(|ui| {
            match crate::app_icon::texture(ctx) {
                Some(icon) => {
                    ui.add(egui::Image::new(&icon).fit_to_exact_size(egui::vec2(48.0, 48.0)));
                }
                None => {
                    ui.label(
                        RichText::new(egui_phosphor::regular::FILM_SLATE)
                            .size(34.0)
                            .color(brand::ACCENT),
                    );
                }
            }
            crate::ui::direction::vertical(ui, |ui| {
                ui.label(RichText::new(ct_brand::APP_NAME).size(24.0).strong());
                let version = ct_i18n::tr!("about-version", version = ct_brand::APP_VERSION);
                let version = match ct_brand::APP_CHANNEL {
                    Some(channel) => format!("{version} ({channel})"),
                    None => version,
                };
                ui.label(RichText::new(version).color(palette.text_weak));
            });
        });
        ui.add_space(10.0);
        for id in ["about-license", "about-ffmpeg", "about-notice"] {
            ui.label(tr(id));
        }
        ui.add_space(6.0);
        companion(ui);
        ui.add_space(6.0);
        ui.label(
            RichText::new(ct_i18n::tr!("about-disclaimer", app = ct_brand::APP_NAME))
                .small()
                .color(palette.text_weak),
        );
        ui.add_space(10.0);
        ui.with_layout(crate::ui::direction::trailing(ui), |ui| {
            if ui.button(tr("dialog-ok")).clicked() {
                app.state.show_about = false;
            }
        });
    });
    if modal.should_close() {
        app.state.show_about = false;
    }
}

/// Text shown as the companion link: the site's host without the scheme.
pub fn companion_link_text() -> &'static str {
    ct_brand::COMPANION_URL
        .strip_prefix("https://")
        .unwrap_or(ct_brand::COMPANION_URL)
}

/// Pointer to the companion product. The browser opens only when the user clicks the
/// link; nothing is fetched otherwise.
fn companion(ui: &mut egui::Ui) {
    ui.label(ct_i18n::tr!(
        "about-companion",
        name = ct_brand::COMPANION_NAME,
        app = ct_brand::APP_NAME
    ));
    ui.hyperlink_to(companion_link_text(), ct_brand::COMPANION_URL)
        .on_hover_text(ct_brand::COMPANION_URL);
}
