//! Properties of annotation clips: text, style, effect and box size.

use crate::ui::direction::GridExt as _;
use crate::ui::widgets::ComboBoxExt as _;
mod audio_source;
mod spectrum;
#[cfg(test)]
mod spectrum_style_tests;
mod waveform;

use ct_i18n::tr;
use ct_model::annotation::{
    AnnotationKind, DEFAULT_FONT, EffectKind, HAlign, LineEnd, Shadow, ShapeKind, Stroke, VAlign,
};
use ct_model::{Annotation, Clip, ClipId, ClipSource};
use egui::{ComboBox, DragValue, Grid, RichText, TextEdit, Ui};
use egui_phosphor::regular as icon;

use crate::app::EditorApp;
use crate::theme::Palette;
use crate::ui::widgets::accessible_name;

/// Short label for an annotation clip: its first line of text or its kind.
pub fn annotation_label(a: &Annotation) -> String {
    if a.freehand.is_some() {
        return tr("recorder-draw-pen");
    }
    if a.sketch.is_some() {
        return tr(match a.kind {
            AnnotationKind::Shape(ShapeKind::Ellipse) => "sketch-circle",
            AnnotationKind::Line {
                start: LineEnd::Arrow,
                ..
            }
            | AnnotationKind::Line {
                end: LineEnd::Arrow,
                ..
            } => "sketch-arrow",
            _ => "sketch-line",
        });
    }
    if let Some(line) = a
        .text
        .as_ref()
        .and_then(|t| t.text.lines().find(|l| !l.trim().is_empty()))
    {
        let line = line.trim();
        return match line.char_indices().nth(40) {
            Some((i, _)) => format!("{}…", &line[..i]),
            None => line.to_owned(),
        };
    }
    tr(match a.kind {
        AnnotationKind::Shape(ShapeKind::Rectangle) if a.text.is_some() => "annotation-text",
        AnnotationKind::Shape(kind) => shape_label(kind),
        AnnotationKind::Line { end, start } => {
            if end == LineEnd::Arrow || start == LineEnd::Arrow {
                "annotation-arrow"
            } else {
                "annotation-line"
            }
        }
        AnnotationKind::Effect(e) => effect_label(e.kind),
        AnnotationKind::AudioLevelBars => "annotation-audio-level-bars",
        AnnotationKind::AudioWaveform => "annotation-audio-waveform",
        AnnotationKind::AudioSpectrum => match a.spectrum_style {
            ct_model::annotation::SpectrumStyle::Bars => "annotation-audio-spectrum",
            ct_model::annotation::SpectrumStyle::Radial { .. } => {
                "annotation-audio-spectrum-radial"
            }
            ct_model::annotation::SpectrumStyle::Line { .. } => "annotation-audio-spectrum-line",
        },
    })
}

fn shape_label(kind: ShapeKind) -> &'static str {
    match kind {
        ShapeKind::Rectangle => "shape-rectangle",
        ShapeKind::RoundedRectangle => "shape-rounded",
        ShapeKind::Ellipse => "shape-ellipse",
        ShapeKind::Triangle => "shape-triangle",
        ShapeKind::SpeechBubble => "shape-bubble",
    }
}

fn effect_label(kind: EffectKind) -> &'static str {
    match kind {
        EffectKind::Blur => "effect-blur",
        EffectKind::Pixelate => "effect-pixelate",
        EffectKind::Highlight => "effect-highlight",
        EffectKind::Spotlight => "effect-spotlight",
    }
}

fn line_end_label(end: LineEnd) -> &'static str {
    match end {
        LineEnd::None => "line-end-none",
        LineEnd::Arrow => "line-end-arrow",
        LineEnd::Dot => "line-end-dot",
    }
}

/// Applies `f` to the annotation of clip `id`: continuous changes (dragging, typing)
/// merge into one undo step, discrete ones (toggles, choices) are separate steps.
fn change(app: &mut EditorApp, id: ClipId, live: bool, f: impl FnOnce(&mut Annotation)) {
    let apply = |c: &mut Clip| {
        if let ClipSource::Annotation(a) = &mut c.source {
            f(a);
        }
    };
    if live {
        app.edit_clip_live("Edit annotation", id, apply);
    } else {
        app.finish_live_edit();
        app.edit("Edit annotation", |p| {
            let r = p.timeline.find(id).ok_or(ct_model::EditError::NotFound)?;
            apply(&mut p.timeline.tracks[r.track].clips[r.index]);
            Ok(())
        });
    }
}

fn section(ui: &mut Ui, glyph: &str, label: &str) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(glyph).color(crate::theme::brand::ACCENT_HOVER));
        ui.label(RichText::new(tr(label)).strong());
    });
    ui.separator();
}

pub fn show(ui: &mut Ui, app: &mut EditorApp, id: ClipId, a: &Annotation, palette: &Palette) {
    sketch_section(ui, app, id, a);
    match a.kind {
        AnnotationKind::Effect(_) => effect_section(ui, app, id, a, palette),
        AnnotationKind::Shape(_) => {
            text_section(ui, app, id, a, palette);
            style_section(ui, app, id, a, palette);
        }
        AnnotationKind::Line { .. } => style_section(ui, app, id, a, palette),
        AnnotationKind::AudioLevelBars
        | AnnotationKind::AudioWaveform
        | AnnotationKind::AudioSpectrum => {
            audio_source::show(ui, app, id, a);
            spectrum::show(ui, app, id, a);
            waveform::show(ui, app, id, a);
            let mut color = a.style.fill.unwrap_or([255; 4]);
            ui.horizontal(|ui| {
                ui.label(tr("prop-color"));
                if crate::ui::widgets::color_button(ui, &mut color, &tr("prop-color")).changed() {
                    change(app, id, true, |a| a.style.fill = Some(color));
                }
            });
        }
    }
    size_section(ui, app, id, a, palette);
    ui.add_space(8.0);
    if ui
        .button(format!(
            "{}  {}",
            icon::STAR,
            tr("annotations-add-favorite")
        ))
        .clicked()
    {
        super::annotations::commands::Command::SaveFavorite.execute(app);
    }
}

fn sketch_section(ui: &mut Ui, app: &mut EditorApp, id: ClipId, a: &Annotation) {
    if !matches!(
        a.kind,
        AnnotationKind::Shape(ShapeKind::Ellipse) | AnnotationKind::Line { .. }
    ) {
        return;
    }
    let mut enabled = a.sketch.is_some();
    if ui.checkbox(&mut enabled, tr("sketch-animate")).changed() {
        super::annotations::commands::Command::ToggleSketch.execute(app);
    }
    if let Some(sketch) = &a.sketch {
        let mut seconds = sketch.duration().as_seconds();
        ui.horizontal(|ui| {
            ui.label(tr("sketch-duration"));
            let response = ui.add(
                DragValue::new(&mut seconds)
                    .range(0.05..=60.0)
                    .speed(0.05)
                    .suffix(" s"),
            );
            crate::ui::widgets::accessible_name(&response, &tr("sketch-duration"));
            if response.changed() {
                change(app, id, true, |a| {
                    if let Some(sketch) = &mut a.sketch {
                        sketch.set_duration(ct_model::Time::from_seconds(seconds));
                    }
                });
            }
        });
    }
}

fn weak(ui: &mut Ui, label: &str, palette: &Palette) {
    ui.label(RichText::new(tr(label)).color(palette.text_weak));
}

fn text_section(ui: &mut Ui, app: &mut EditorApp, id: ClipId, a: &Annotation, palette: &Palette) {
    section(ui, icon::TEXT_AA, "prop-text");
    let Some(block) = &a.text else {
        if ui
            .button(format!("{}  {}", icon::TEXT_T, tr("prop-add-text")))
            .clicked()
        {
            super::annotations::commands::Command::AddText.execute(app);
        }
        return;
    };
    let mut content = block.text.clone();
    let response = ui.add(
        TextEdit::multiline(&mut content)
            .desired_rows(3)
            .desired_width(f32::INFINITY)
            .id_salt(("annotation_text", id)),
    );
    accessible_name(&response, &tr("prop-text"));
    if ui.is_rect_visible(response.rect) && app.fonts.needs_cjk_for_text(&content) {
        app.fonts
            .ensure_cjk(ui.ctx(), app.settings.effective_language());
    }
    if response.changed() {
        change(app, id, true, |a| {
            if let Some(t) = &mut a.text {
                t.text = content;
            }
        });
    }
    ui.add_space(4.0);
    Grid::new("annotation_text_grid")
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show_in_direction(ui, |ui| {
            crate::ui::direction::cells(
                ui,
                |ui| {
                    weak(ui, "prop-font", palette);
                },
                |ui| {
                    let current = if block.font == DEFAULT_FONT {
                        tr("font-default")
                    } else {
                        block.font.clone()
                    };
                    let mut picked = None;
                    ComboBox::from_id_salt(("annotation_font", id))
                        .width(170.0)
                        .selected_text(current)
                        .height(320.0)
                        .show_choices(ui, |ui| {
                            if ui
                                .selectable_label(block.font == DEFAULT_FONT, tr("font-default"))
                                .clicked()
                            {
                                picked = Some(DEFAULT_FONT.to_owned());
                            }
                            let families = app
                                .state
                                .font_families
                                .get_or_insert_with(ct_draw::font_families);
                            for family in families.iter() {
                                if ui.selectable_label(*family == block.font, family).clicked() {
                                    picked = Some(family.clone());
                                }
                            }
                        });
                    if let Some(font) = picked {
                        change(app, id, false, |a| {
                            if let Some(t) = &mut a.text {
                                t.font = font;
                            }
                        });
                    }
                },
            );

            weak(ui, "prop-font-size", palette);
            ui.horizontal(|ui| {
                let mut size = block.size;
                if ui
                    .add(
                        DragValue::new(&mut size)
                            .range(6.0..=600.0)
                            .speed(0.5)
                            .suffix(" px"),
                    )
                    .changed()
                {
                    change(app, id, true, |a| {
                        if let Some(t) = &mut a.text {
                            t.size = size;
                        }
                    });
                }
                let mut color = block.color;
                if crate::ui::widgets::color_button(ui, &mut color, &tr("prop-color")).changed() {
                    change(app, id, true, |a| {
                        if let Some(t) = &mut a.text {
                            t.color = color;
                        }
                    });
                }
                for (glyph, bold, hint) in [
                    (icon::TEXT_B, true, "prop-bold"),
                    (icon::TEXT_ITALIC, false, "prop-italic"),
                ] {
                    let on = if bold { block.bold } else { block.italic };
                    if ui
                        .selectable_label(on, glyph)
                        .on_hover_text(tr(hint))
                        .clicked()
                    {
                        change(app, id, false, |a| {
                            if let Some(t) = &mut a.text {
                                if bold {
                                    t.bold = !on;
                                } else {
                                    t.italic = !on;
                                }
                            }
                        });
                    }
                }
            });
            ui.end_row();

            crate::ui::direction::cells(
                ui,
                |ui| {
                    weak(ui, "prop-align", palette);
                },
                |ui| {
                    ui.horizontal(|ui| {
                        for (glyph, align) in [
                            (icon::TEXT_ALIGN_LEFT, HAlign::Left),
                            (icon::TEXT_ALIGN_CENTER, HAlign::Center),
                            (icon::TEXT_ALIGN_RIGHT, HAlign::Right),
                        ] {
                            if ui.selectable_label(block.align == align, glyph).clicked() {
                                change(app, id, false, |a| {
                                    if let Some(t) = &mut a.text {
                                        t.align = align;
                                    }
                                });
                            }
                        }
                        ui.separator();
                        for (glyph, valign) in [
                            (icon::ALIGN_TOP, VAlign::Top),
                            (icon::ALIGN_CENTER_VERTICAL, VAlign::Middle),
                            (icon::ALIGN_BOTTOM, VAlign::Bottom),
                        ] {
                            if ui.selectable_label(block.valign == valign, glyph).clicked() {
                                change(app, id, false, |a| {
                                    if let Some(t) = &mut a.text {
                                        t.valign = valign;
                                    }
                                });
                            }
                        }
                    });
                },
            );

            weak(ui, "prop-outline", palette);
            ui.horizontal(|ui| {
                let mut on = block.outline.is_some();
                if crate::ui::widgets::row_checkbox(ui, &mut on, &tr("prop-outline")).changed() {
                    change(app, id, false, |a| {
                        if let Some(t) = &mut a.text {
                            t.outline = on.then_some(Stroke {
                                color: [0, 0, 0, 255],
                                width: 4.0,
                                dashed: false,
                            });
                        }
                    });
                }
                if let Some(outline) = block.outline {
                    stroke_editor(ui, outline, false, |stroke| {
                        change(app, id, true, |a| {
                            if let Some(t) = &mut a.text {
                                t.outline = Some(stroke);
                            }
                        })
                    });
                }
            });
            ui.end_row();
        });
}

/// Color, width and (optionally) dash controls; calls `on_change` with the new stroke.
fn stroke_editor(ui: &mut Ui, stroke: Stroke, dash: bool, on_change: impl FnOnce(Stroke)) {
    let mut s = stroke;
    let mut changed =
        crate::ui::widgets::color_button(ui, &mut s.color, &tr("prop-color")).changed();
    let response = ui.add(
        DragValue::new(&mut s.width)
            .range(0.5..=100.0)
            .speed(0.2)
            .suffix(" px"),
    );
    crate::ui::widgets::accessible_name(&response, &tr("recorder-draw-width"));
    changed |= response.changed();
    if dash {
        changed |= crate::ui::widgets::row_checkbox(ui, &mut s.dashed, &tr("prop-dashed"))
            .on_hover_text(tr("prop-dashed"))
            .changed();
    }
    if changed {
        on_change(s);
    }
}

fn style_section(ui: &mut Ui, app: &mut EditorApp, id: ClipId, a: &Annotation, palette: &Palette) {
    section(ui, icon::PALETTE, "prop-style");
    let is_line = matches!(a.kind, AnnotationKind::Line { .. });
    Grid::new("annotation_style_grid")
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show_in_direction(ui, |ui| {
            if !is_line {
                crate::ui::direction::cells(
                    ui,
                    |ui| {
                        weak(ui, "prop-fill", palette);
                    },
                    |ui| {
                        ui.horizontal(|ui| {
                            let mut on = a.style.fill.is_some();
                            if crate::ui::widgets::row_checkbox(ui, &mut on, &tr("prop-fill"))
                                .changed()
                            {
                                change(app, id, false, |a| {
                                    a.style.fill = on.then_some([255, 255, 255, 255]);
                                });
                            }
                            if let Some(mut fill) = a.style.fill
                                && crate::ui::widgets::color_button(ui, &mut fill, &tr("prop-fill"))
                                    .changed()
                            {
                                change(app, id, true, |a| a.style.fill = Some(fill));
                            }
                        });
                    },
                );
            }

            weak(
                ui,
                if is_line { "prop-line" } else { "prop-border" },
                palette,
            );
            ui.horizontal(|ui| {
                if !is_line {
                    let mut on = a.style.stroke.is_some();
                    if crate::ui::widgets::row_checkbox(ui, &mut on, &tr("prop-border")).changed() {
                        change(app, id, false, |a| {
                            a.style.stroke = on.then_some(Stroke {
                                color: [0, 0, 0, 255],
                                width: 6.0,
                                dashed: false,
                            });
                        });
                    }
                }
                if let Some(stroke) = a.style.stroke {
                    stroke_editor(ui, stroke, true, |s| {
                        change(app, id, true, |a| a.style.stroke = Some(s))
                    });
                }
            });
            ui.end_row();

            if let AnnotationKind::Line { start, end } = a.kind
                && a.freehand.is_none()
            {
                for (label, current, is_start) in [
                    ("prop-line-start", start, true),
                    ("prop-line-end", end, false),
                ] {
                    crate::ui::direction::cells(
                        ui,
                        |ui| {
                            weak(ui, label, palette);
                        },
                        |ui| {
                            let mut picked = None;
                            ComboBox::from_id_salt((label, id))
                                .selected_text(tr(line_end_label(current)))
                                .show_choices(ui, |ui| {
                                    for option in [LineEnd::None, LineEnd::Arrow, LineEnd::Dot] {
                                        if ui
                                            .selectable_label(
                                                current == option,
                                                tr(line_end_label(option)),
                                            )
                                            .clicked()
                                        {
                                            picked = Some(option);
                                        }
                                    }
                                });
                            if let Some(option) = picked {
                                change(app, id, false, |a| {
                                    if let AnnotationKind::Line { start, end } = &mut a.kind {
                                        if is_start {
                                            *start = option;
                                        } else {
                                            *end = option;
                                        }
                                    }
                                });
                            }
                        },
                    );
                }
            }

            if matches!(
                a.kind,
                AnnotationKind::Shape(ShapeKind::RoundedRectangle | ShapeKind::SpeechBubble)
            ) {
                crate::ui::direction::cells(
                    ui,
                    |ui| {
                        weak(ui, "prop-corner-radius", palette);
                    },
                    |ui| {
                        let mut radius = a.style.corner_radius;
                        if ui
                            .add(
                                DragValue::new(&mut radius)
                                    .range(0.0..=1000.0)
                                    .speed(0.5)
                                    .suffix(" px"),
                            )
                            .changed()
                        {
                            change(app, id, true, |a| a.style.corner_radius = radius);
                        }
                    },
                );
            }

            weak(ui, "prop-shadow", palette);
            ui.horizontal(|ui| {
                let mut on = a.style.shadow.is_some();
                if crate::ui::widgets::row_checkbox(ui, &mut on, &tr("prop-shadow")).changed() {
                    change(app, id, false, |a| {
                        a.style.shadow = on.then(Shadow::default)
                    });
                }
                if let Some(mut shadow) = a.style.shadow {
                    let mut changed =
                        crate::ui::widgets::color_button(ui, &mut shadow.color, &tr("prop-shadow"))
                            .changed();
                    changed |= ui
                        .add(
                            DragValue::new(&mut shadow.blur)
                                .range(0.0..=100.0)
                                .speed(0.2),
                        )
                        .on_hover_text(tr("prop-shadow-blur"))
                        .changed();
                    changed |= ui
                        .add(
                            DragValue::new(&mut shadow.offset[1])
                                .range(-200.0..=200.0)
                                .speed(0.2),
                        )
                        .on_hover_text(tr("prop-shadow-distance"))
                        .changed();
                    if changed {
                        shadow.offset[0] = shadow.offset[1] * 0.66;
                        change(app, id, true, |a| a.style.shadow = Some(shadow));
                    }
                }
            });
            ui.end_row();
        });
}

fn effect_section(ui: &mut Ui, app: &mut EditorApp, id: ClipId, a: &Annotation, palette: &Palette) {
    let AnnotationKind::Effect(effect) = a.kind else {
        return;
    };
    section(ui, icon::DROP_HALF, "prop-effect");
    Grid::new("annotation_effect_grid")
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show_in_direction(ui, |ui| {
            crate::ui::direction::cells(
                ui,
                |ui| {
                    weak(ui, "prop-effect-type", palette);
                },
                |ui| {
                    let mut picked = None;
                    ComboBox::from_id_salt(("effect_kind", id))
                        .selected_text(tr(effect_label(effect.kind)))
                        .show_choices(ui, |ui| {
                            for kind in EffectKind::ALL {
                                if ui
                                    .selectable_label(effect.kind == kind, tr(effect_label(kind)))
                                    .clicked()
                                {
                                    picked = Some(kind);
                                }
                            }
                        });
                    if let Some(kind) = picked.filter(|k| *k != effect.kind) {
                        change(app, id, false, |a| {
                            let fresh = Annotation::effect(kind);
                            a.kind = fresh.kind;
                            a.style.fill = fresh.style.fill;
                        });
                    }
                },
            );

            let ratio = matches!(effect.kind, EffectKind::Highlight | EffectKind::Spotlight);
            let amount_label = match effect.kind {
                EffectKind::Blur => "prop-blur-radius",
                EffectKind::Pixelate => "prop-block-size",
                EffectKind::Highlight => "prop-strength",
                EffectKind::Spotlight => "prop-dimming",
            };
            weak(ui, amount_label, palette);
            let range = effect.kind.amount_range();
            let mut value = if ratio {
                effect.amount * 100.0
            } else {
                effect.amount
            };
            let slider = if ratio {
                egui::Slider::new(&mut value, 0.0..=100.0).suffix(" %")
            } else {
                egui::Slider::new(&mut value, range).suffix(" px")
            };
            let response = ui.add(slider);
            crate::ui::widgets::accessible_name(&response, &tr(amount_label));
            if response.changed() {
                let amount = if ratio { value / 100.0 } else { value };
                change(app, id, true, |a| {
                    if let AnnotationKind::Effect(e) = &mut a.kind {
                        e.amount = amount;
                    }
                });
            }
            ui.end_row();

            crate::ui::direction::cells(
                ui,
                |ui| {
                    weak(ui, "prop-feather", palette);
                },
                |ui| {
                    let mut feather = effect.feather;
                    if ui
                        .add(egui::Slider::new(&mut feather, 0.0..=200.0).suffix(" px"))
                        .changed()
                    {
                        change(app, id, true, |a| {
                            if let AnnotationKind::Effect(e) = &mut a.kind {
                                e.feather = feather;
                            }
                        });
                    }
                },
            );

            weak(ui, "prop-effect-shape", palette);
            ui.horizontal(|ui| {
                for (ellipse, glyph, label) in [
                    (false, icon::RECTANGLE, "shape-rectangle"),
                    (true, icon::CIRCLE_DASHED, "shape-ellipse"),
                ] {
                    if ui
                        .selectable_label(effect.ellipse == ellipse, glyph)
                        .on_hover_text(tr(label))
                        .clicked()
                    {
                        change(app, id, false, |a| {
                            if let AnnotationKind::Effect(e) = &mut a.kind {
                                e.ellipse = ellipse;
                            }
                        });
                    }
                }
            });
            ui.end_row();

            if effect.kind == EffectKind::Highlight {
                crate::ui::direction::cells(
                    ui,
                    |ui| {
                        weak(ui, "prop-color", palette);
                    },
                    |ui| {
                        let mut color = a.style.fill.unwrap_or([255, 236, 64, 255]);
                        if crate::ui::widgets::color_button(ui, &mut color, &tr("prop-color"))
                            .changed()
                        {
                            change(app, id, true, |a| a.style.fill = Some(color));
                        }
                    },
                );
            }
        });
}

fn size_section(ui: &mut Ui, app: &mut EditorApp, id: ClipId, a: &Annotation, palette: &Palette) {
    section(ui, icon::BOUNDING_BOX, "prop-size");
    Grid::new("annotation_size_grid")
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show_in_direction(ui, |ui| {
            for (i, label) in ["prop-width", "prop-height"].iter().enumerate() {
                crate::ui::direction::cells(
                    ui,
                    |ui| {
                        weak(ui, label, palette);
                    },
                    |ui| {
                        let mut v = a.size[i];
                        let response = ui.add(
                            DragValue::new(&mut v)
                                .range(4.0..=16384.0)
                                .speed(1.0)
                                .suffix(" px"),
                        );
                        crate::ui::widgets::accessible_name(&response, &tr(label));
                        if response.changed() {
                            change(app, id, true, |a| a.size[i] = v);
                        }
                    },
                );
            }
        });
}
