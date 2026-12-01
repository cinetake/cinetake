//! Visual identity: colors, spacing, corner radii and text sizes.

use egui::{Color32, Context, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Theme, Visuals};

use crate::settings::ThemeChoice;

/// Colors shared by both themes.
pub mod brand {
    use egui::Color32;

    /// Violet identity for editing handles, active controls and primary actions.
    pub const ACCENT: Color32 = Color32::from_rgb(0x8B, 0x5C, 0xF6);
    pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0xA0, 0x7C, 0xF8);
    /// Solid buttons retain readable white labels in both themes.
    pub const ACCENT_SOLID: Color32 = Color32::from_rgb(0x7C, 0x3A, 0xED);
    pub const ACCENT_TEXT: Color32 = Color32::WHITE;
    /// Record button and recording indicators.
    pub const RECORD: Color32 = Color32::from_rgb(0xE5, 0x48, 0x4D);
    /// Timeline playhead.
    pub const PLAYHEAD: Color32 = Color32::from_rgb(0xF5, 0xA5, 0x24);
}

/// Theme-dependent colors for custom-painted widgets.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    /// Behind the canvas.
    pub backdrop: Color32,
    pub panel: Color32,
    /// Headers and toolbars inside panels.
    pub panel_raised: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_weak: Color32,
    /// Foreground accent adapted to the surrounding surface.
    pub accent: Color32,
    pub primary: Color32,
    pub primary_text: Color32,
    pub ruler: Color32,
    pub track: Color32,
    pub track_alt: Color32,
    /// Mix of the clip's semantic color into its track surface.
    pub clip_tint: f32,
    pub tab_selected: Color32,
    pub tab_hover: Color32,
}

impl Palette {
    pub const DARK: Palette = Palette {
        backdrop: Color32::from_gray(10),
        panel: Color32::from_gray(14),
        panel_raised: Color32::from_gray(23),
        border: Color32::from_gray(42),
        text: Color32::from_gray(245),
        text_weak: Color32::from_gray(163),
        accent: brand::ACCENT_HOVER,
        primary: brand::ACCENT_SOLID,
        primary_text: brand::ACCENT_TEXT,
        ruler: Color32::from_gray(23),
        track: Color32::from_gray(19),
        track_alt: Color32::from_gray(23),
        clip_tint: 0.30,
        tab_selected: Color32::from_rgb(0x2D, 0x2A, 0x3F),
        tab_hover: Color32::from_gray(30),
    };

    pub const LIGHT: Palette = Palette {
        backdrop: Color32::from_gray(250),
        panel: Color32::WHITE,
        panel_raised: Color32::from_gray(250),
        border: Color32::from_gray(229),
        text: Color32::from_gray(23),
        text_weak: Color32::from_gray(105),
        accent: Color32::from_rgb(0x6D, 0x28, 0xD9),
        primary: brand::ACCENT_SOLID,
        primary_text: brand::ACCENT_TEXT,
        ruler: Color32::from_gray(250),
        track: Color32::from_gray(253),
        track_alt: Color32::from_gray(248),
        clip_tint: 0.14,
        tab_selected: Color32::from_rgb(0xE6, 0xDF, 0xFD),
        tab_hover: Color32::from_gray(245),
    };

    pub fn of(ui: &egui::Ui) -> Palette {
        if ui.visuals().dark_mode {
            Palette::DARK
        } else {
            Palette::LIGHT
        }
    }
}

/// Applies colors, spacing and text sizes for both themes and selects the active one.
pub fn apply(ctx: &Context, choice: ThemeChoice) {
    ctx.set_visuals_of(Theme::Dark, visuals(true));
    ctx.set_visuals_of(Theme::Light, visuals(false));
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(6.0, 5.0);
        style.spacing.button_padding = egui::vec2(8.0, 4.0);
        style.spacing.interact_size.y = 24.0;
        style.spacing.menu_margin = egui::Margin::same(6);
        style.text_styles = [
            (
                TextStyle::Small,
                FontId::new(11.0, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(13.5, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(13.5, FontFamily::Proportional),
            ),
            (
                TextStyle::Heading,
                FontId::new(18.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(12.5, FontFamily::Monospace),
            ),
        ]
        .into();
    });
    ctx.set_theme(match choice {
        ThemeChoice::Dark => egui::ThemePreference::Dark,
        ThemeChoice::Light => egui::ThemePreference::Light,
        ThemeChoice::System => egui::ThemePreference::System,
    });
}

fn visuals(dark: bool) -> Visuals {
    let p = if dark { Palette::DARK } else { Palette::LIGHT };
    let mut v = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let radius = CornerRadius::same(8);

    v.panel_fill = p.panel;
    v.window_fill = p.panel_raised;
    v.extreme_bg_color = if dark {
        Color32::from_gray(10)
    } else {
        Color32::WHITE
    };
    v.faint_bg_color = p.panel_raised;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(8);
    v.hyperlink_color = p.accent;
    v.error_fg_color = if dark {
        Color32::from_rgb(0xFF, 0x6B, 0x6B)
    } else {
        Color32::from_rgb(0xB4, 0x23, 0x2C)
    };
    v.selection.bg_fill = if dark {
        Color32::from_rgb(0x5B, 0x3F, 0xB5)
    } else {
        Color32::from_rgb(0xC9, 0xB8, 0xFB)
    };
    v.selection.stroke = Stroke::new(1.0, p.text);
    v.weak_text_color = Some(p.text_weak);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.panel;
    w.noninteractive.weak_bg_fill = p.panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);

    let (inactive, hovered, active) = if dark {
        (
            Color32::from_gray(30),
            Color32::from_gray(38),
            Color32::from_gray(48),
        )
    } else {
        (
            Color32::from_gray(245),
            Color32::from_gray(237),
            Color32::from_gray(229),
        )
    };
    w.inactive.bg_fill = inactive;
    w.inactive.weak_bg_fill = inactive;
    w.inactive.fg_stroke = Stroke::new(1.0, p.text);
    w.inactive.bg_stroke = Stroke::NONE;
    w.hovered.bg_fill = hovered;
    w.hovered.weak_bg_fill = hovered;
    w.hovered.fg_stroke = Stroke::new(1.5, p.text);
    w.hovered.bg_stroke = Stroke::new(1.0, p.accent.gamma_multiply(0.6));
    w.active.bg_fill = active;
    w.active.weak_bg_fill = active;
    w.active.fg_stroke = Stroke::new(1.5, p.text);
    w.active.bg_stroke = Stroke::new(1.0, p.accent);
    w.open.bg_fill = hovered;
    w.open.weak_bg_fill = hovered;
    for wv in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        wv.corner_radius = radius;
    }
    v
}
