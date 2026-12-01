//! Annotations drawer: built-in style presets and favorites. Click a tile to add it at
//! the playhead, or drag it onto the timeline.

use std::collections::HashMap;

use ct_i18n::tr;
use ct_model::Annotation;
use ct_model::annotation::{
    EffectKind, HAlign, LineEnd, Shadow, ShapeKind, Stroke, TextBlock, VAlign,
};
use egui::{
    Color32, ColorImage, Rect, Response, RichText, Sense, StrokeKind, TextureHandle,
    TextureOptions, Ui, vec2,
};
use egui_phosphor::regular as icon;

use crate::app::EditorApp;
use crate::theme::{Palette, brand};

pub mod commands;
pub mod keystrokes;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Category {
    #[default]
    Callouts,
    Shapes,
    Arrows,
    Effects,
    Sketches,
    Keystrokes,
    Favorites,
    Visualizers,
}

impl Category {
    const ALL: [Category; 8] = [
        Category::Callouts,
        Category::Shapes,
        Category::Arrows,
        Category::Effects,
        Category::Sketches,
        Category::Keystrokes,
        Category::Favorites,
        Category::Visualizers,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Callouts => "annotations-callouts",
            Category::Shapes => "annotations-shapes",
            Category::Arrows => "annotations-arrows",
            Category::Effects => "annotations-effects",
            Category::Sketches => "sketch-category",
            Category::Keystrokes => "keystroke-category",
            Category::Favorites => "annotations-favorites",
            Category::Visualizers => "annotations-visualizers",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Category::Callouts => icon::TEXT_T,
            Category::Shapes => icon::SHAPES,
            Category::Arrows => icon::ARROW_UP_RIGHT,
            Category::Effects => icon::DROP_HALF,
            Category::Sketches => icon::PENCIL,
            Category::Keystrokes => icon::KEYBOARD,
            Category::Favorites => icon::STAR,
            Category::Visualizers => icon::WAVEFORM,
        }
    }
}

/// Drawer state: the open category and rendered tile thumbnails.
#[derive(Default)]
pub struct AnnotationsState {
    pub(super) favorites_revision: u64,
    pub category: Category,
    pub callout_options: ct_model::callouts::CalloutOptions,
    thumbnails: HashMap<(u64, u32, u32), TextureHandle>,
}

const ACCENT: [u8; 4] = [124, 92, 255, 255];
const RED: [u8; 4] = [235, 64, 52, 255];
const YELLOW: [u8; 4] = [255, 205, 40, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];
const INK: [u8; 4] = [24, 24, 28, 255];

fn text(content: String, size: f32, color: [u8; 4]) -> TextBlock {
    TextBlock {
        text: content,
        size,
        color,
        ..TextBlock::default()
    }
}

/// Built-in presets of a category (sample text in the UI language).
pub fn presets(category: Category) -> Vec<Annotation> {
    let sample = tr("annotation-sample-text");
    match category {
        Category::Callouts => vec![
            Annotation {
                text: Some(TextBlock {
                    bold: true,
                    ..text(tr("annotation-sample-title"), 96.0, WHITE)
                }),
                style: ct_model::annotation::ShapeStyle {
                    fill: None,
                    shadow: Some(Shadow::default()),
                    ..Default::default()
                },
                ..Annotation::text("")
            },
            Annotation {
                text: Some(TextBlock {
                    outline: Some(Stroke {
                        color: INK,
                        width: 6.0,
                        dashed: false,
                    }),
                    bold: true,
                    ..text(sample.clone(), 72.0, YELLOW)
                }),
                ..Annotation::text("")
            },
            Annotation {
                size: [900.0, 160.0],
                text: Some(TextBlock {
                    align: HAlign::Left,
                    ..text(sample.clone(), 56.0, WHITE)
                }),
                ..Annotation::shape(ShapeKind::RoundedRectangle, [18, 18, 24, 210])
            },
            Annotation {
                text: Some(text(sample.clone(), 56.0, INK)),
                style: ct_model::annotation::ShapeStyle {
                    fill: Some(WHITE),
                    shadow: Some(Shadow::default()),
                    ..Default::default()
                },
                ..Annotation::shape(ShapeKind::SpeechBubble, WHITE)
            },
            Annotation {
                text: Some(TextBlock {
                    bold: true,
                    ..text(sample.clone(), 56.0, WHITE)
                }),
                style: ct_model::annotation::ShapeStyle {
                    corner_radius: 150.0,
                    ..Annotation::shape(ShapeKind::RoundedRectangle, ACCENT).style
                },
                ..Annotation::shape(ShapeKind::RoundedRectangle, ACCENT)
            },
            Annotation {
                size: [700.0, 400.0],
                text: Some(TextBlock {
                    align: HAlign::Left,
                    valign: VAlign::Top,
                    ..text(sample, 48.0, INK)
                }),
                style: ct_model::annotation::ShapeStyle {
                    corner_radius: 6.0,
                    shadow: Some(Shadow::default()),
                    ..Annotation::shape(ShapeKind::RoundedRectangle, [255, 236, 140, 255]).style
                },
                ..Annotation::shape(ShapeKind::RoundedRectangle, [255, 236, 140, 255])
            },
        ],
        Category::Shapes => {
            let outlined = |kind, color| Annotation {
                style: ct_model::annotation::ShapeStyle {
                    fill: None,
                    stroke: Some(Stroke {
                        color,
                        width: 10.0,
                        dashed: false,
                    }),
                    corner_radius: 24.0,
                    shadow: None,
                },
                ..Annotation::shape(kind, color)
            };
            vec![
                outlined(ShapeKind::Rectangle, RED),
                outlined(ShapeKind::Ellipse, RED),
                outlined(ShapeKind::RoundedRectangle, YELLOW),
                Annotation::shape(ShapeKind::RoundedRectangle, ACCENT),
                Annotation::shape(ShapeKind::Ellipse, YELLOW),
                Annotation::shape(ShapeKind::Triangle, RED),
                Annotation {
                    style: ct_model::annotation::ShapeStyle {
                        stroke: Some(Stroke {
                            color: WHITE,
                            width: 6.0,
                            dashed: true,
                        }),
                        fill: None,
                        corner_radius: 0.0,
                        shadow: None,
                    },
                    ..Annotation::shape(ShapeKind::Rectangle, WHITE)
                },
                Annotation::shape(ShapeKind::SpeechBubble, WHITE),
            ]
        }
        Category::Arrows => {
            let line = |color, width: f32, start, end, dashed| {
                let mut a = Annotation::arrow(color);
                a.kind = ct_model::annotation::AnnotationKind::Line { start, end };
                if let Some(stroke) = &mut a.style.stroke {
                    stroke.width = width;
                    stroke.dashed = dashed;
                }
                a
            };
            vec![
                line(RED, 12.0, LineEnd::None, LineEnd::Arrow, false),
                line(YELLOW, 20.0, LineEnd::None, LineEnd::Arrow, false),
                line(WHITE, 10.0, LineEnd::Arrow, LineEnd::Arrow, false),
                line(RED, 10.0, LineEnd::None, LineEnd::Arrow, true),
                line(WHITE, 8.0, LineEnd::Dot, LineEnd::Dot, false),
                line(ACCENT, 8.0, LineEnd::None, LineEnd::None, false),
            ]
        }
        Category::Effects => EffectKind::ALL
            .into_iter()
            .map(Annotation::effect)
            .collect(),
        Category::Sketches => {
            let mut circle = Annotation::shape(ShapeKind::Ellipse, RED);
            circle.size = [360.0, 360.0];
            circle.style.fill = None;
            circle.style.stroke = Some(Stroke {
                color: RED,
                width: 10.0,
                dashed: false,
            });
            let arrow = Annotation::arrow(YELLOW);
            let mut line = Annotation::arrow(WHITE);
            line.kind = ct_model::annotation::AnnotationKind::Line {
                start: LineEnd::None,
                end: LineEnd::None,
            };
            [circle, arrow, line]
                .into_iter()
                .map(|mut a| {
                    a.sketch = Some(ct_model::sketch::Sketch::default());
                    a
                })
                .collect()
        }
        Category::Keystrokes => Vec::new(),
        Category::Favorites => Vec::new(),
        Category::Visualizers => {
            let mut bars = Annotation::audio_level_bars();
            bars.style.fill = Some(ACCENT);
            let mut waveform = Annotation::audio_waveform();
            waveform.style.fill = Some(ACCENT);
            let mut spectrum = Annotation::audio_spectrum();
            spectrum.style.fill = Some(ACCENT);
            let mut radial = Annotation::audio_spectrum();
            radial.size = [360.0, 360.0];
            radial.style.fill = Some(ACCENT);
            radial.spectrum_style = ct_model::annotation::SpectrumStyle::RADIAL;
            let mut line = Annotation::audio_spectrum();
            line.style.fill = Some(ACCENT);
            line.spectrum_style = ct_model::annotation::SpectrumStyle::LINE;
            vec![bars, waveform, spectrum, radial, line]
        }
    }
}

fn effect_icon(kind: EffectKind) -> (&'static str, &'static str) {
    match kind {
        EffectKind::Blur => (icon::DROP, "effect-blur"),
        EffectKind::Pixelate => (icon::GRID_FOUR, "effect-pixelate"),
        EffectKind::Highlight => (icon::HIGHLIGHTER, "effect-highlight"),
        EffectKind::Spotlight => (icon::FLASHLIGHT, "effect-spotlight"),
    }
}

pub fn show(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for category in Category::ALL {
            let selected = app.state.annotations.category == category;
            let text = RichText::new(format!("{}  {}", category.icon(), tr(category.label())));
            if ui.selectable_label(selected, text).clicked() {
                commands::Command::Open(category).execute(app);
            }
        }
    });
    ui.add_space(8.0);
    let category = app.state.annotations.category;
    if category == Category::Keystrokes {
        keystrokes::show(ui, app, palette);
        return;
    }
    ui.label(
        RichText::new(tr("annotations-hint"))
            .small()
            .color(palette.text_weak),
    );
    ui.add_space(6.0);

    let items = if category == Category::Favorites {
        app.settings.favorite_annotations.clone()
    } else {
        presets(category)
    };
    if items.is_empty() {
        crate::ui::tools::empty_state(ui, icon::STAR, &tr("annotations-no-favorites"), palette);
        return;
    }
    let mut remove_favorite = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        let gap = 8.0;
        let width = ((ui.available_width() - gap) / 2.0).floor();
        let size = vec2(width, (width * 0.62).round());
        for (row, pair) in items.chunks(2).enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (col, annotation) in pair.iter().enumerate() {
                    let response = tile(ui, app, annotation, size, palette);
                    if response.drag_started() {
                        response.dnd_set_drag_payload(annotation.clone());
                    }
                    if response.clicked() {
                        if category == Category::Favorites {
                            if let Some(command) =
                                commands::FavoriteCommand::for_index(app, row * 2 + col, false)
                            {
                                command.execute(app);
                            }
                        } else {
                            app.add_annotation(annotation.clone(), None, app.state.playhead);
                        }
                    }
                    if category == Category::Favorites {
                        response.context_menu(|ui| {
                            if ui
                                .button(format!(
                                    "{}  {}",
                                    icon::TRASH,
                                    tr("annotations-remove-favorite")
                                ))
                                .clicked()
                            {
                                remove_favorite = Some(row * 2 + col);
                                ui.close();
                            }
                        });
                    }
                }
            });
            ui.add_space(gap);
        }
    });
    if let Some(index) = remove_favorite
        && let Some(command) = commands::FavoriteCommand::for_index(app, index, true)
    {
        command.execute(app);
    }
}

fn tile(
    ui: &mut Ui,
    app: &mut EditorApp,
    annotation: &Annotation,
    size: egui::Vec2,
    palette: &Palette,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let label = crate::ui::annotation_props::annotation_label(annotation);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
    crate::ui::widgets::accessible_name(&response, &label);
    let response = response.on_hover_cursor(egui::CursorIcon::Grab);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter_at(rect);
    let hovered = response.hovered();
    // Mid-gray backdrop so white and black styles are both visible.
    painter.rect_filled(rect, 6, Color32::from_gray(if hovered { 92 } else { 78 }));
    if let ct_model::annotation::AnnotationKind::Effect(effect) = annotation.kind {
        let (glyph, label) = effect_icon(effect.kind);
        painter.text(
            rect.center() - vec2(0.0, 9.0),
            egui::Align2::CENTER_CENTER,
            glyph,
            egui::FontId::proportional(26.0),
            Color32::WHITE,
        );
        painter.text(
            rect.center_bottom() - vec2(0.0, 14.0),
            egui::Align2::CENTER_CENTER,
            tr(label),
            egui::FontId::proportional(12.0),
            Color32::WHITE,
        );
    } else if let Some(texture) = thumbnail(ui, app, annotation, rect.shrink(8.0)) {
        let tex_size = texture.size_vec2() / ui.ctx().pixels_per_point();
        let fit = Rect::from_center_size(rect.center(), tex_size);
        painter.image(
            texture.id(),
            fit,
            Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    if hovered {
        painter.rect_stroke(
            rect,
            6,
            egui::Stroke::new(1.5, brand::ACCENT_HOVER),
            StrokeKind::Inside,
        );
    } else {
        painter.rect_stroke(
            rect,
            6,
            egui::Stroke::new(1.0, palette.border),
            StrokeKind::Inside,
        );
    }
    response
}

/// Rendered preview of `annotation` fitting into `area` (cached).
fn thumbnail(
    ui: &Ui,
    app: &mut EditorApp,
    annotation: &Annotation,
    area: Rect,
) -> Option<TextureHandle> {
    let ppp = ui.ctx().pixels_per_point();
    let (w, h) = ((area.width() * ppp) as u32, (area.height() * ppp) as u32);
    let key = (annotation.fingerprint(), w, h);
    let cache = &mut app.state.annotations.thumbnails;
    if let Some(texture) = cache.get(&key) {
        return Some(texture.clone());
    }
    let margin = ct_draw::margin(annotation);
    let full = [
        annotation.size[0] + 2.0 * margin,
        annotation.size[1] + 2.0 * margin,
    ];
    let scale = (w as f32 / full[0]).min(h as f32 / full[1]);
    // Illustrative thumbnail values never enter the annotation or project.
    let waveform = std::array::from_fn(|column| {
        let x = column as f32 / (ct_draw::WAVEFORM_BUCKETS - 1) as f32;
        let envelope = 0.15 + 0.7 * (x * std::f32::consts::TAU * 2.0).sin().abs();
        ct_draw::WaveformBucket {
            min: [-envelope, -envelope * 0.5],
            max: [envelope * 0.7, envelope],
        }
    });
    let spectrum = std::array::from_fn(|channel| {
        std::array::from_fn(|band| {
            let x = (band + channel * 5) as f32 / 31.0;
            0.12 + 0.8 * (x * std::f32::consts::TAU).sin().abs()
        })
    });
    let raster = ct_draw::rasterize_with_audio_signals(
        annotation,
        scale,
        ct_model::Time(i64::MAX),
        Some([0.1, 0.01]),
        Some(&waveform),
        Some(&spectrum),
    )?;
    let image = ColorImage::from_rgba_premultiplied(
        [raster.width as usize, raster.height as usize],
        &raster.rgba,
    );
    let texture = ui
        .ctx()
        .load_texture("annotation-thumbnail", image, TextureOptions::LINEAR);
    if cache.len() > 200 {
        cache.clear();
    }
    cache.insert(key, texture.clone());
    Some(texture)
}
