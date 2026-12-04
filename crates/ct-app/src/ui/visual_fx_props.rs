//! "Visual effects" section of the clip properties: every effect of the clip as a
//! collapsible group with its settings, a reset and a remove button.

use crate::ui::direction::GridExt as _;
use crate::ui::widgets::ComboBoxExt as _;
use ct_engine::layer_style::has_visual_effects;
use ct_i18n::tr;
use ct_model::effects::{
    BackgroundRemoval, Border, COLOR_PRESETS, ChromaKey, ColorAdjust, DeviceKind, DropShadow, Glow,
    MaskShape, MotionBlur, RoundedCorners, VisualEffects,
};
use ct_model::{Clip, ClipId, EditError, Time};
use egui::collapsing_header::CollapsingState;
use egui::{Button, Color32, ComboBox, DragValue, Grid, RichText, Slider, Ui};
use egui_phosphor::regular as icon;

use crate::app::EditorApp;
use crate::theme::{Palette, brand};
use crate::ui::visual_fx::commands::{Command, Preset};
use crate::ui::visual_fx::{self, FxKind, FxPayload};
use crate::ui::widgets::{accessible_toggle, icon_button};

#[path = "visual_fx_props/motion_camera.rs"]
pub(crate) mod motion_camera;

/// Width of the label column of the effect groups.
const LABEL_WIDTH: f32 = 84.0;

/// Key colors offered as one-click choices.
const GREEN_SCREEN: [u8; 3] = [0, 177, 64];
const BLUE_SCREEN: [u8; 3] = [0, 71, 187];

/// Applies `f` to the clip's effects (`live`: part of a drag or color pick, merged into
/// one undo step).
fn change(app: &mut EditorApp, id: ClipId, live: bool, f: impl FnOnce(&mut VisualEffects)) {
    if live {
        app.edit_clip_live("Visual effect", id, |c| f(&mut c.effects));
    } else {
        app.finish_live_edit();
        app.edit("Visual effect", |p| {
            let r = p.timeline.find(id).ok_or(EditError::NotFound)?;
            f(&mut p.timeline.tracks[r.track].clips[r.index].effects);
            Ok(())
        });
    }
}

fn weak(ui: &mut Ui, label: &str, palette: &Palette) {
    ui.label(RichText::new(tr(label)).color(palette.text_weak));
}

/// A percentage slider for a value in `range` (as fractions); returns the new value.
fn percent(ui: &mut Ui, value: f32, range: std::ops::RangeInclusive<f32>) -> Option<f32> {
    let mut v = value * 100.0;
    let range = range.start() * 100.0..=range.end() * 100.0;
    ui.add(Slider::new(&mut v, range).suffix(" %").max_decimals(0))
        .changed()
        .then_some(v / 100.0)
}

/// A slider in pixels; returns the new value.
fn pixels(ui: &mut Ui, value: f32, max: f32) -> Option<f32> {
    let mut v = value;
    ui.add(Slider::new(&mut v, 0.0..=max).suffix(" px").max_decimals(1))
        .changed()
        .then_some(v)
}

pub fn show(ui: &mut Ui, app: &mut EditorApp, id: ClipId, clip: &Clip, palette: &Palette) {
    if !has_visual_effects(&clip.source) {
        return;
    }
    let fx = clip.effects.clone();
    ui.add_space(10.0);
    let mut add = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new(icon::MAGIC_WAND).color(brand::ACCENT_HOVER));
        ui.label(RichText::new(tr("prop-visual-fx")).strong());
        ui.with_layout(crate::ui::direction::trailing(ui), |ui| {
            ui.menu_button(format!("{}  {}", icon::PLUS, tr("visual-fx-add")), |ui| {
                let addable = FxKind::ALL
                    .into_iter()
                    .filter(|k| k.applies_to(clip) && !k.is_active(&fx));
                for kind in addable {
                    if ui
                        .button(format!("{}  {}", kind.icon(), tr(kind.label())))
                        .clicked()
                    {
                        add = Some(kind);
                        ui.close();
                    }
                }
            });
        });
    });
    ui.separator();
    if let Some(kind) = add {
        visual_fx::apply(app, &[id], FxPayload::Effect(kind));
    }
    let active: Vec<FxKind> = FxKind::ALL
        .into_iter()
        .filter(|k| k.is_active(&fx))
        .collect();
    if active.is_empty() {
        ui.label(
            RichText::new(tr("visual-fx-none"))
                .small()
                .color(palette.text_weak),
        );
    }
    for kind in active {
        group(ui, app, clip, &fx, kind, palette);
    }
}

/// What a group header asks for.
enum HeaderAction {
    Reset,
    Remove,
}

fn group(
    ui: &mut Ui,
    app: &mut EditorApp,
    clip: &Clip,
    fx: &VisualEffects,
    kind: FxKind,
    palette: &Palette,
) {
    let state_id = ui.make_persistent_id(("visual_fx_group", kind));
    let (_, header, _) = CollapsingState::load_with_default_open(ui.ctx(), state_id, true)
        .show_header(ui, |ui| {
            ui.label(RichText::new(kind.icon()).color(brand::ACCENT_HOVER));
            ui.label(tr(kind.label()));
            let mut action = None;
            ui.with_layout(crate::ui::direction::trailing(ui), |ui| {
                let remove = Command::Remove(kind);
                if icon_button(ui, icon::TRASH, &remove.label(), remove.enabled(app)).clicked() {
                    action = Some(HeaderAction::Remove);
                }
                if icon_button(
                    ui,
                    icon::ARROW_COUNTER_CLOCKWISE,
                    &Command::Reset(kind).label(),
                    Command::Reset(kind).enabled(app),
                )
                .clicked()
                {
                    action = Some(HeaderAction::Reset);
                }
            });
            action
        })
        .body(|ui| {
            // The same label width in every group lines the controls up.
            Grid::new(("visual_fx_grid", kind))
                .num_columns(2)
                .min_col_width(LABEL_WIDTH)
                .spacing([8.0, 6.0])
                .show_in_direction(ui, |ui| controls(ui, app, clip, fx, kind, palette));
            if kind == FxKind::Lut {
                lut_status(ui, app, fx, palette);
            }
            if kind == FxKind::MotionBlur {
                motion_camera::show(ui, app, clip.id, motion_camera::MotionOption::Camera);
                motion_camera::show(ui, app, clip.id, motion_camera::MotionOption::Content);
                let blur = app
                    .project()
                    .timeline
                    .clip(clip.id)
                    .and_then(|clip| clip.effects.motion_blur);
                let include_camera = blur.is_some_and(|blur| blur.include_camera);
                let include_content = blur.is_some_and(|blur| blur.include_content);
                ui.label(
                    RichText::new(tr(if include_content {
                        "fx-motion-content-scope"
                    } else if include_camera {
                        "fx-motion-camera-scope"
                    } else {
                        "fx-motion-blur-scope"
                    }))
                    .small()
                    .color(palette.text_weak),
                );
                if include_camera {
                    ui.label(
                        RichText::new(tr("fx-motion-camera-blur-note"))
                            .small()
                            .color(palette.text_weak),
                    );
                }
            }
        });
    match header.inner {
        Some(HeaderAction::Remove) => Command::Remove(kind).execute(app),
        Some(HeaderAction::Reset) => Command::Reset(kind).execute(app),
        None => {}
    }
}

fn controls(
    ui: &mut Ui,
    app: &mut EditorApp,
    clip: &Clip,
    fx: &VisualEffects,
    kind: FxKind,
    palette: &Palette,
) {
    let id = clip.id;
    match kind {
        FxKind::ChromaKey => chroma_key(ui, app, id, fx, palette),
        FxKind::BackgroundRemoval => background_removal(ui, app, id, fx, palette),
        FxKind::Color => color(ui, app, id, fx, palette),
        FxKind::Lut => lut(ui, app, id, fx, palette),
        FxKind::Mask => mask(ui, app, id, fx, palette),
        FxKind::FreezeRegion => freeze_region(ui, app, clip, palette),
        FxKind::Corners => {
            let Some(corners) = fx.corners else { return };
            weak(ui, "prop-corner-radius", palette);
            if let Some(radius) = pixels(ui, corners.radius, 400.0) {
                change(app, id, true, |f| {
                    f.corners = Some(RoundedCorners { radius })
                });
            }
            ui.end_row();
        }
        FxKind::Border => {
            let Some(mut border) = fx.border else { return };
            weak(ui, "prop-color", palette);
            if crate::ui::widgets::color_button(ui, &mut border.color, &tr("prop-color")).changed()
            {
                change(app, id, true, |f| f.border = Some(border));
            }
            ui.end_row();
            crate::ui::direction::cells(
                ui,
                |ui| {
                    weak(ui, "prop-width", palette);
                },
                |ui| {
                    if let Some(width) = pixels(ui, border.width, 100.0) {
                        change(app, id, true, |f| {
                            f.border = Some(Border { width, ..border })
                        });
                    }
                },
            );
        }
        FxKind::Shadow => {
            let Some(mut shadow) = fx.shadow else { return };
            weak(ui, "prop-color", palette);
            if crate::ui::widgets::color_button(ui, &mut shadow.color, &tr("prop-color")).changed()
            {
                change(app, id, true, |f| f.shadow = Some(shadow));
            }
            ui.end_row();
            crate::ui::direction::cells(
                ui,
                |ui| {
                    weak(ui, "fx-offset", palette);
                },
                |ui| {
                    ui.horizontal(|ui| {
                        let mut changed = false;
                        for (axis, label) in [(0, "X"), (1, "Y")] {
                            ui.label(RichText::new(label).color(palette.text_weak));
                            changed |= ui
                                .add(
                                    DragValue::new(&mut shadow.offset[axis])
                                        .range(-400.0..=400.0)
                                        .speed(0.5)
                                        .suffix(" px")
                                        .max_decimals(1),
                                )
                                .changed();
                        }
                        if changed {
                            change(app, id, true, |f| f.shadow = Some(shadow));
                        }
                    });
                },
            );
            weak(ui, "fx-blur", palette);
            if let Some(blur) = pixels(ui, shadow.blur, 150.0) {
                change(app, id, true, |f| {
                    f.shadow = Some(DropShadow { blur, ..shadow })
                });
            }
            ui.end_row();
        }
        FxKind::Glow => {
            let Some(mut glow) = fx.glow else { return };
            weak(ui, "prop-color", palette);
            if crate::ui::widgets::color_button(ui, &mut glow.color, &tr("prop-color")).changed() {
                change(app, id, true, |f| f.glow = Some(glow));
            }
            ui.end_row();
            crate::ui::direction::cells(
                ui,
                |ui| {
                    weak(ui, "fx-radius", palette);
                },
                |ui| {
                    if let Some(radius) = pixels(ui, glow.radius, 150.0) {
                        change(app, id, true, |f| f.glow = Some(Glow { radius, ..glow }));
                    }
                },
            );
            weak(ui, "fx-intensity", palette);
            if let Some(intensity) = percent(ui, glow.intensity, 0.0..=2.0) {
                change(app, id, true, |f| f.glow = Some(Glow { intensity, ..glow }));
            }
            ui.end_row();
        }
        FxKind::DeviceFrame => device_frame(ui, app, id, fx, palette),
        FxKind::MotionBlur => {
            let Some(blur) = fx.motion_blur else { return };
            weak(ui, "fx-motion-exposure", palette);
            let mut milliseconds = blur.exposure.as_seconds() * 1000.0;
            // A held pointer/text edit belongs to this actual local owner. Do not
            // include revision: each accepted movement advances that number.
            let owner = (
                "motion_exposure",
                app.doc.instance_id(),
                app.doc.editor.identity_epoch(),
                app.doc.editor.path(),
                id,
            );
            let response = ui
                .push_id(owner, |ui| {
                    ui.add(
                        DragValue::new(&mut milliseconds)
                            .speed(0.1)
                            .range(0.0..=MotionBlur::MAX_EXPOSURE.as_seconds() * 1000.0)
                            .max_decimals(9),
                    )
                })
                .inner;
            crate::ui::widgets::accessible_name(&response, &tr("fx-motion-exposure"));
            if response.changed()
                && milliseconds.is_finite()
                && ui.is_enabled()
                && Command::Reset(FxKind::MotionBlur).enabled(app)
            {
                let exposure = Time::from_seconds(milliseconds / 1000.0);
                change(app, id, true, |fx| {
                    if let Some(blur) = &mut fx.motion_blur {
                        blur.exposure = exposure;
                    }
                });
            }
            ui.end_row();
        }
    }
}

fn chroma_key(ui: &mut Ui, app: &mut EditorApp, id: ClipId, fx: &VisualEffects, palette: &Palette) {
    let Some(mut key) = fx.chroma_key else { return };
    weak(ui, "fx-key-color", palette);
    ui.horizontal(|ui| {
        let response = ui.color_edit_button_srgb(&mut key.color);
        crate::ui::widgets::accessible_name(&response, &tr("fx-key-color"));
        if response.changed() {
            change(app, id, true, |f| f.chroma_key = Some(key));
        }
        for (label, color) in [("fx-key-green", GREEN_SCREEN), ("fx-key-blue", BLUE_SCREEN)] {
            let [r, g, b] = color;
            let swatch = RichText::new(icon::CIRCLE_HALF_TILT).color(Color32::from_rgb(r, g, b));
            let response = ui.button((swatch, tr(label)));
            crate::ui::widgets::accessible_name(&response, &tr(label));
            if response.clicked() {
                Command::Preset(if color == GREEN_SCREEN {
                    Preset::KeyGreen
                } else {
                    Preset::KeyBlue
                })
                .execute(app);
            }
        }
    });
    ui.end_row();
    type Field = fn(&mut ChromaKey) -> &mut f32;
    let fields: [(&str, Field); 3] = [
        ("fx-tolerance", |k| &mut k.tolerance),
        ("fx-softness", |k| &mut k.softness),
        ("fx-despill", |k| &mut k.despill),
    ];
    for (label, field) in fields {
        crate::ui::direction::cells(
            ui,
            |ui| {
                weak(ui, label, palette);
            },
            |ui| {
                if let Some(v) = percent(ui, *field(&mut key), 0.0..=1.0) {
                    *field(&mut key) = v;
                    change(app, id, true, |f| f.chroma_key = Some(key));
                }
            },
        );
    }
}

fn background_removal(
    ui: &mut Ui,
    app: &mut EditorApp,
    id: ClipId,
    fx: &VisualEffects,
    palette: &Palette,
) {
    use crate::mask_analysis::ClipMask;
    let Some(removal) = fx.background_removal else {
        return;
    };
    weak(ui, "fx-bgr-mask", palette);
    ui.vertical(|ui| match crate::mask_analysis::clip_status(app, id) {
        ClipMask::NoModel => {
            ui.label(tr("fx-bgr-status-no-model"));
            let setup = crate::actions::Action::BackgroundRemovalModel;
            if ui.button(setup.label()).clicked() {
                app.execute(ui.ctx(), setup);
            }
        }
        ClipMask::NoCache => {
            ui.label(tr("fx-bgr-status-no-cache"));
        }
        ClipMask::Unavailable => {
            ui.label(tr("fx-bgr-status-unavailable"));
        }
        ClipMask::Waiting | ClipMask::Running(_) => {
            if let ClipMask::Running(fraction) = crate::mask_analysis::clip_status(app, id) {
                ui.add(egui::ProgressBar::new(fraction).show_percentage());
                ui.label(tr("fx-bgr-status-running"));
            } else {
                ui.label(tr("fx-bgr-status-waiting"));
            }
            if ui.button(Command::CancelMasks.label()).clicked() {
                Command::CancelMasks.execute(app);
            }
        }
        ClipMask::Ready => {
            ui.label(tr("fx-bgr-status-ready"));
        }
        ClipMask::Failed(failure) => {
            ui.colored_label(
                ui.visuals().error_fg_color,
                ct_i18n::tr!("fx-bgr-status-failed", reason = failure.message()),
            );
            if ui.button(Command::RetryMask.label()).clicked() {
                Command::RetryMask.execute(app);
            }
        }
    });
    ui.end_row();
    weak(ui, "fx-bgr-edge", palette);
    if let Some(edge) = percent(ui, removal.edge, -1.0..=1.0) {
        change(app, id, true, |f| {
            f.background_removal = Some(BackgroundRemoval { edge, ..removal })
        });
    }
    ui.end_row();
    weak(ui, "fx-softness", palette);
    if let Some(softness) = percent(ui, removal.softness, 0.0..=1.0) {
        change(app, id, true, |f| {
            f.background_removal = Some(BackgroundRemoval {
                softness,
                ..removal
            })
        });
    }
    ui.end_row();
}

/// Name of the look `adjust` matches, if any.
fn current_look(adjust: &ColorAdjust) -> Option<usize> {
    COLOR_PRESETS.iter().position(|(_, look)| look == adjust)
}

fn color(ui: &mut Ui, app: &mut EditorApp, id: ClipId, fx: &VisualEffects, palette: &Palette) {
    let Some(adjust) = fx.color else { return };
    weak(ui, "fx-look", palette);
    let selected = current_look(&adjust)
        .map_or_else(|| tr("fx-look-custom"), |i| tr(&visual_fx::look_label(i)));
    let mut picked = None;
    ComboBox::from_id_salt(("fx_look", id))
        .selected_text(selected)
        .show_choices(ui, |ui| {
            for index in 0..COLOR_PRESETS.len() {
                let is = current_look(&adjust) == Some(index);
                if ui
                    .selectable_label(is, tr(&visual_fx::look_label(index)))
                    .clicked()
                {
                    picked = Some(index);
                }
            }
        });
    if let Some(index) = picked {
        change(app, id, false, |f| f.color = Some(COLOR_PRESETS[index].1));
    }
    ui.end_row();
    type Field = fn(&mut ColorAdjust) -> &mut f32;
    let fields: [(&str, Field); 4] = [
        ("fx-brightness", |c| &mut c.brightness),
        ("fx-contrast", |c| &mut c.contrast),
        ("fx-saturation", |c| &mut c.saturation),
        ("fx-temperature", |c| &mut c.temperature),
    ];
    for (label, field) in fields {
        crate::ui::direction::cells(
            ui,
            |ui| {
                weak(ui, label, palette);
            },
            |ui| {
                let mut copy = adjust;
                if let Some(v) = percent(ui, *field(&mut copy), -1.0..=1.0) {
                    *field(&mut copy) = v;
                    change(app, id, true, |f| f.color = Some(copy));
                }
            },
        );
    }
    weak(ui, "fx-gamma", palette);
    let mut gamma = adjust.gamma;
    if ui
        .add(Slider::new(&mut gamma, 0.2..=3.0).max_decimals(2))
        .changed()
    {
        change(app, id, true, |f| {
            f.color = Some(ColorAdjust { gamma, ..adjust })
        });
    }
    ui.end_row();
}

fn lut(ui: &mut Ui, app: &mut EditorApp, id: ClipId, fx: &VisualEffects, palette: &Palette) {
    let Some(filter) = &fx.lut else { return };
    weak(ui, "fx-lut-file", palette);
    if ui
        .button(format!("{}  {}", icon::FOLDER_OPEN, tr("fx-lut-choose")))
        .on_hover_text(filter.path.display().to_string())
        .clicked()
    {
        Command::ChooseLut.execute(app);
    }
    ui.end_row();
    crate::ui::direction::cells(
        ui,
        |ui| {
            weak(ui, "prop-strength", palette);
        },
        |ui| {
            if let Some(strength) = percent(ui, filter.strength, 0.0..=1.0) {
                change(app, id, true, |f| {
                    if let Some(l) = &mut f.lut {
                        l.strength = strength;
                    }
                });
            }
        },
    );
}

/// The LUT's file name and what it holds, or why it is not applied (below the grid,
/// where long texts can wrap).
fn lut_status(ui: &mut Ui, app: &mut EditorApp, fx: &VisualEffects, palette: &Palette) {
    let Some(filter) = &fx.lut else { return };
    let name = filter
        .path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let (text, color) = match app.scene_cache.lut_status(&filter.path) {
        Ok(info) => {
            let mut text = ct_i18n::tr!("fx-lut-info", size = info.size as i64);
            if let Some(title) = info.title.filter(|t| !t.is_empty()) {
                text = format!("{title} · {text}");
            }
            (format!("{}  {name}\n{text}", icon::FILE), palette.text_weak)
        }
        Err(err) => (
            format!(
                "{}  {name}\n{}",
                icon::WARNING,
                visual_fx::lut_error_text(&err)
            ),
            brand::RECORD,
        ),
    };
    ui.add_space(2.0);
    ui.add(egui::Label::new(RichText::new(text).small().color(color)).wrap())
        .on_hover_text(filter.path.display().to_string());
}

/// The settings a mask and a freeze region share.
#[derive(Debug, Clone, Copy)]
struct Region {
    shape: MaskShape,
    /// Left, top, width and height as fractions of the uncropped picture.
    rect: [f32; 4],
    radius: f32,
    feather: f32,
}

/// Where an area effect keeps its [`Region`].
struct RegionField {
    get: fn(&VisualEffects) -> Option<Region>,
    set: fn(&mut VisualEffects, Region),
    /// The area stays inside the picture (a freeze region); a mask may reach beyond it.
    inside: bool,
}

const MASK: RegionField = RegionField {
    get: |fx| {
        fx.mask.map(|m| Region {
            shape: m.shape,
            rect: m.rect,
            radius: m.radius,
            feather: m.feather,
        })
    },
    set: |fx, r| {
        if let Some(m) = &mut fx.mask {
            (m.shape, m.rect, m.radius, m.feather) = (r.shape, r.rect, r.radius, r.feather);
        }
    },
    inside: false,
};

const FREEZE: RegionField = RegionField {
    get: |fx| {
        fx.freeze.map(|f| Region {
            shape: f.shape,
            rect: f.rect,
            radius: f.radius,
            feather: f.feather,
        })
    },
    set: |fx, r| {
        if let Some(f) = &mut fx.freeze {
            (f.shape, f.rect, f.radius, f.feather) = (r.shape, r.rect, r.radius, r.feather);
        }
    },
    inside: true,
};

/// Range of a region's position (`i` 0, 1) or size (2, 3) in percent. Inside the
/// picture each one stops where the area would leave it.
fn region_range(field: &RegionField, rect: [f32; 4], i: usize) -> std::ops::RangeInclusive<f32> {
    let min_size = crate::ui::picture_region::MIN_SIZE * 100.0;
    match (field.inside, i < 2) {
        (false, true) => -100.0..=200.0,
        (false, false) => min_size..=300.0,
        // A position stops where the far side reaches the edge, a size where it does
        // from the position.
        (true, true) => 0.0..=(100.0 - rect[i + 2] * 100.0).max(0.0),
        (true, false) => min_size..=(100.0 - rect[i - 2] * 100.0).max(min_size),
    }
}

/// Shape, position, size, corner radius and soft edge of an area effect; `shape_row`
/// adds controls after the shapes.
fn region_controls(
    ui: &mut Ui,
    app: &mut EditorApp,
    id: ClipId,
    fx: &VisualEffects,
    field: &RegionField,
    palette: &Palette,
    shape_row: impl FnOnce(&mut Ui, &mut EditorApp),
) {
    let Some(region) = (field.get)(fx) else {
        return;
    };
    let set = field.set;
    weak(ui, "fx-mask-shape", palette);
    ui.horizontal(|ui| {
        for (shape, glyph, label) in [
            (MaskShape::Rectangle, icon::RECTANGLE, "shape-rectangle"),
            (MaskShape::Ellipse, icon::CIRCLE, "shape-ellipse"),
        ] {
            let response = ui.selectable_label(region.shape == shape, glyph);
            accessible_toggle(&response, &tr(label), region.shape == shape);
            if response.on_hover_text(tr(label)).clicked() {
                Command::Preset(Preset::shape(field.inside, shape)).execute(app);
            }
        }
        shape_row(ui, app);
    });
    ui.end_row();
    // Left, top, width and height in percent of the uncropped picture.
    let mut rect = region.rect;
    let mut changed = false;
    let mut edit = |ui: &mut Ui, i: usize| {
        let mut v = rect[i] * 100.0;
        let response = ui.add(
            DragValue::new(&mut v)
                .range(region_range(field, region.rect, i))
                .clamp_existing_to_range(false)
                .speed(0.2)
                .suffix(" %")
                .max_decimals(1),
        );
        if response.changed() {
            rect[i] = v / 100.0;
            changed = true;
        }
    };
    weak(ui, "fx-mask-position", palette);
    ui.horizontal(|ui| {
        for (i, axis) in ["X", "Y"].into_iter().enumerate() {
            ui.label(RichText::new(axis).color(palette.text_weak));
            edit(ui, i);
        }
    });
    ui.end_row();
    for (i, label) in [(2, "prop-width"), (3, "prop-height")] {
        crate::ui::direction::cells(
            ui,
            |ui| {
                weak(ui, label, palette);
            },
            |ui| {
                edit(ui, i);
            },
        );
    }
    if changed {
        change(app, id, true, |f| set(f, Region { rect, ..region }));
    }
    if region.shape == MaskShape::Rectangle {
        crate::ui::direction::cells(
            ui,
            |ui| {
                weak(ui, "prop-corner-radius", palette);
            },
            |ui| {
                if let Some(radius) = pixels(ui, region.radius, 400.0) {
                    change(app, id, true, |f| set(f, Region { radius, ..region }));
                }
            },
        );
    }
    weak(ui, "prop-feather", palette);
    if let Some(feather) = pixels(ui, region.feather, 200.0) {
        change(app, id, true, |f| set(f, Region { feather, ..region }));
    }
    ui.end_row();
}

fn mask(ui: &mut Ui, app: &mut EditorApp, id: ClipId, fx: &VisualEffects, palette: &Palette) {
    let Some(mask) = fx.mask else { return };
    region_controls(ui, app, id, fx, &MASK, palette, |ui, app| {
        ui.separator();
        let mut invert = mask.invert;
        if ui.checkbox(&mut invert, tr("fx-invert")).changed() {
            Command::Preset(if invert {
                Preset::MaskInverted
            } else {
                Preset::MaskNormal
            })
            .execute(app);
        }
    });
}

/// The freeze region's area, its frame (a media time, which trims, splits and speed
/// changes keep) and the switch for editing it on the canvas.
fn freeze_region(ui: &mut Ui, app: &mut EditorApp, clip: &Clip, palette: &Palette) {
    let Some(freeze) = clip.effects.freeze else {
        return;
    };
    let id = clip.id;
    region_controls(ui, app, id, &clip.effects, &FREEZE, palette, |_, _| {});
    weak(ui, "fx-freeze-frame", palette);
    ui.label(RichText::new(freeze.frame.timecode(app.frame_rate())).monospace());
    ui.end_row();
    crate::ui::direction::cells(
        ui,
        |ui| {
            ui.label("");
        },
        |ui| {
            let button = Button::new(format!(
                "{}  {}",
                icon::CROSSHAIR,
                tr("fx-freeze-use-playhead")
            ));
            if ui
                .add_enabled(Command::SampleFreeze.enabled(app), button)
                .clicked()
            {
                Command::SampleFreeze.execute(app);
            }
        },
    );
    ui.label("");
    let editing = app.state.canvas.region_edit == Some(id);
    let name = tr("fx-freeze-edit");
    let response = ui.selectable_label(editing, format!("{}  {name}", icon::BOUNDING_BOX));
    accessible_toggle(&response, &name, editing);
    if response.on_hover_text(tr("fx-freeze-edit-hint")).clicked() {
        (if editing {
            Command::FinishFreeze
        } else {
            Command::EditFreeze
        })
        .execute(app);
    }
    ui.end_row();
}

fn device_label(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Laptop => "fx-device-laptop",
        DeviceKind::Monitor => "fx-device-monitor",
        DeviceKind::Phone => "fx-device-phone",
        DeviceKind::Tablet => "fx-device-tablet",
        DeviceKind::Browser => "fx-device-browser",
    }
}

fn device_icon(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Laptop => icon::LAPTOP,
        DeviceKind::Monitor => icon::MONITOR,
        DeviceKind::Phone => icon::DEVICE_MOBILE,
        DeviceKind::Tablet => icon::DEVICE_TABLET,
        DeviceKind::Browser => icon::BROWSER,
    }
}

fn device_frame(
    ui: &mut Ui,
    app: &mut EditorApp,
    id: ClipId,
    fx: &VisualEffects,
    palette: &Palette,
) {
    let Some(frame) = fx.device_frame else { return };
    weak(ui, "fx-device", palette);
    let mut picked = None;
    ComboBox::from_id_salt(("fx_device", id))
        .selected_text(format!(
            "{}  {}",
            device_icon(frame.kind),
            tr(device_label(frame.kind))
        ))
        .show_choices(ui, |ui| {
            for kind in DeviceKind::ALL {
                let text = format!("{}  {}", device_icon(kind), tr(device_label(kind)));
                if ui.selectable_label(frame.kind == kind, text).clicked() {
                    picked = Some(kind);
                }
            }
        });
    if let Some(kind) = picked {
        Command::Preset(Preset::device(kind)).execute(app);
    }
    ui.end_row();
    crate::ui::direction::cells(
        ui,
        |ui| {
            weak(ui, "fx-finish", palette);
        },
        |ui| {
            ui.horizontal(|ui| {
                for (light, label) in [(false, "fx-finish-dark"), (true, "fx-finish-light")] {
                    if ui
                        .selectable_label(frame.light == light, tr(label))
                        .clicked()
                    {
                        Command::Preset(if light {
                            Preset::DeviceLight
                        } else {
                            Preset::DeviceDark
                        })
                        .execute(app);
                    }
                }
            });
        },
    );
}
