//! Tests the actual painted button, not a duplicated theme-color prediction.
use crate::settings::ThemeChoice;
use egui::{Color32, Rect, Shape};
use egui_kittest::{Harness, kittest::Queryable};

fn inspect(
    shape: &Shape,
    label: &str,
    bounds: Rect,
    text: &mut Vec<Color32>,
    fills: &mut Vec<Color32>,
) {
    match shape {
        Shape::Vec(shapes) => {
            for shape in shapes {
                inspect(shape, label, bounds, text, fills);
            }
        }
        Shape::Text(painted) if painted.galley.job.text == label => {
            let color = painted.override_text_color.unwrap_or_else(|| {
                let color = painted.galley.job.sections[0].format.color;
                if color == Color32::PLACEHOLDER {
                    painted.fallback_color
                } else {
                    color
                }
            });
            text.push(color);
        }
        Shape::Rect(painted)
            if painted.rect.min.distance(bounds.min) < 0.01
                && painted.rect.max.distance(bounds.max) < 0.01 =>
        {
            fills.push(painted.fill);
        }
        _ => {}
    }
}

fn luminance(color: Color32) -> f64 {
    let linear = |byte: u8| {
        let value = f64::from(byte) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
}

fn check(theme: ThemeChoice) {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(430.0, 200.0))
        .build_ui(move |ui| {
            crate::theme::apply(ui.ctx(), theme);
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(Color32::from_rgb(27, 28, 34))
                        .inner_margin(8),
                )
                .show(ui, |ui| {
                    crate::ui::recorder::finishing_status_panel(
                        ui,
                        false,
                        Some("Generated worker startup error"),
                    );
                });
        });
    harness.run_steps(4);
    let label = ct_i18n::tr("recorder-finalizer-retry");
    let button = harness.get_by_role_and_label(egui::accesskit::Role::Button, &label);
    let bounds = button.rect();
    assert!(harness.ctx.viewport_rect().contains_rect(bounds));
    let mut text = Vec::new();
    let mut fills = Vec::new();
    for shape in &harness.output().shapes {
        inspect(&shape.shape, &label, bounds, &mut text, &mut fills);
    }
    assert_eq!(
        text.len(),
        1,
        "the accessible Retry label must actually be painted once"
    );
    assert_eq!(
        fills.len(),
        1,
        "match the actual Retry button background by its observed bounds"
    );
    let (foreground, background) = (text[0], fills[0]);
    assert_eq!(foreground.a(), 255, "settled text must be opaque");
    assert_eq!(background.a(), 255, "settled button must be opaque");
    let (a, b) = (luminance(foreground), luminance(background));
    let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
    assert!(
        contrast >= 4.5,
        "Retry text {foreground:?} on actual fill {background:?}: contrast {contrast:.3}"
    );
    assert_eq!(
        harness.ctx.global_style().visuals.dark_mode,
        theme == ThemeChoice::Dark,
        "status widget must not change the editor theme"
    );
}

#[test]
fn recorder_retry_contrast_in_light_editor_theme() {
    check(ThemeChoice::Light);
}

#[test]
fn recorder_retry_contrast_in_dark_editor_theme_control() {
    check(ThemeChoice::Dark);
}
