//! Cursor effects drawer and the cursor rows of the clip properties. They apply to
//! clips of recordings that come with cursor data.

use crate::ui::direction::GridExt as _;
use crate::ui::widgets::ComboBoxExt as _;
mod commands;
pub use commands::Command;

use ct_i18n::tr;
use ct_model::cursor_effects::{
    ClickRings, ClickSound, ClickStyle, CursorEffects, CursorHighlight, CursorMagnify,
    CursorSpotlight,
};
use ct_model::{Clip, ClipId};
use egui::{Grid, RichText, Sense, Slider, StrokeKind, Ui, vec2};
use egui_phosphor::regular as icon;

use crate::app::EditorApp;
use crate::theme::{Palette, brand};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Preset {
    Highlight,
    Spotlight,
    Magnify,
    Clicks,
    Target,
    Sound,
    Smooth,
    Larger,
    Hide,
}

impl Preset {
    const ALL: [Preset; 9] = [
        Preset::Highlight,
        Preset::Spotlight,
        Preset::Magnify,
        Preset::Clicks,
        Preset::Target,
        Preset::Sound,
        Preset::Smooth,
        Preset::Larger,
        Preset::Hide,
    ];

    fn icon(self) -> &'static str {
        match self {
            Preset::Highlight => icon::SUN,
            Preset::Spotlight => icon::CIRCLE_HALF,
            Preset::Magnify => icon::MAGNIFYING_GLASS,
            Preset::Clicks => icon::CURSOR_CLICK,
            Preset::Target => icon::CROSSHAIR,
            Preset::Sound => icon::SPEAKER_HIGH,
            Preset::Smooth => icon::WAVE_SINE,
            Preset::Larger => icon::ARROWS_OUT,
            Preset::Hide => icon::EYE_SLASH,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Preset::Highlight => "cursor-highlight",
            Preset::Spotlight => "cursor-spotlight",
            Preset::Magnify => "cursor-magnify",
            Preset::Clicks => "cursor-clicks",
            Preset::Target => "cursor-click-target",
            Preset::Sound => "cursor-click-sound",
            Preset::Smooth => "cursor-smooth",
            Preset::Larger => "cursor-larger",
            Preset::Hide => "cursor-hide",
        }
    }

    fn apply(self, fx: &mut CursorEffects) {
        match self {
            Preset::Highlight => fx.highlight = Some(CursorHighlight::default()),
            Preset::Spotlight => fx.spotlight = Some(CursorSpotlight::default()),
            Preset::Magnify => fx.magnify = Some(CursorMagnify::default()),
            Preset::Clicks => fx.clicks = Some(ClickRings::default()),
            Preset::Target => fx.clicks.get_or_insert_default().style = ClickStyle::Target,
            Preset::Sound => fx.click_sound = Some(ClickSound::default()),
            Preset::Smooth => fx.smoothing = 0.6,
            Preset::Larger => fx.scale = 1.6,
            Preset::Hide => fx.hidden = true,
        }
    }
}

/// Selected clips whose media has recorded cursor data.
fn cursor_clips(app: &EditorApp) -> Vec<ClipId> {
    cursor_clips_from(app, &app.state.selection)
}

fn cursor_clips_from(app: &EditorApp, ids: &[ClipId]) -> Vec<ClipId> {
    if app.is_focused_scope_locked() {
        return Vec::new();
    }
    ids.iter()
        .copied()
        .filter(|id| {
            app.project().timeline.find(*id).is_some_and(|r| {
                let track = &app.project().timeline.tracks[r.track];
                !track.locked && has_cursor_data(app, &track.clips[r.index])
            })
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickFeedback {
    Rings,
    Target,
    SoundOn,
    SoundOff,
}

pub fn can_click_feedback(app: &EditorApp) -> bool {
    !cursor_clips(app).is_empty()
}

pub fn apply_click_feedback(app: &mut EditorApp, feedback: ClickFeedback) {
    Command::Feedback(feedback).execute_on(app, &app.state.selection.clone());
}

pub fn has_cursor_data(app: &EditorApp, clip: &Clip) -> bool {
    app.project().cursor_path(clip).is_some()
}

pub fn show(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    egui::ScrollArea::vertical()
        .id_salt("cursor-drawer")
        .show(ui, |ui| show_contents(ui, app, palette));
}

fn show_contents(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    if let [id] = app.state.selection.as_slice()
        && let Some(clip) = app.project().timeline.clip(*id).cloned()
        && has_cursor_data(app, &clip)
    {
        crate::ui::cursor_edit::controls(ui, app, &clip);
        if app.state.canvas.cursor_edit.is_some() {
            return;
        }
        ui.separator();
    }
    ui.label(
        RichText::new(tr("cursor-hint"))
            .small()
            .color(palette.text_weak),
    );
    ui.add_space(8.0);
    let gap = 8.0;
    let width = ((ui.available_width() - gap) / 2.0).floor();
    for pair in Preset::ALL.chunks(2) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for preset in pair {
                let command = Command::from_preset(*preset);
                if ui
                    .add_enabled_ui(command.enabled(app), |ui| {
                        tile(ui, *preset, vec2(width, 64.0), palette)
                    })
                    .inner
                    .clicked()
                {
                    command.execute(app, ui.ctx());
                }
            }
        });
        ui.add_space(gap);
    }
}

fn tile(ui: &mut Ui, preset: Preset, size: egui::Vec2, palette: &Palette) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    crate::ui::widgets::accessible_name(&response, &tr(preset.label()));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let hovered = response.hovered();
        painter.rect_filled(rect, 6, palette.tab_hover);
        painter.text(
            rect.center() - vec2(0.0, 9.0),
            egui::Align2::CENTER_CENTER,
            preset.icon(),
            egui::FontId::proportional(22.0),
            if hovered {
                brand::ACCENT_HOVER
            } else {
                palette.text
            },
        );
        painter.text(
            rect.center_bottom() - vec2(0.0, 13.0),
            egui::Align2::CENTER_CENTER,
            tr(preset.label()),
            egui::FontId::proportional(12.0),
            palette.text,
        );
        let stroke = if hovered {
            egui::Stroke::new(1.5, brand::ACCENT_HOVER)
        } else {
            egui::Stroke::new(1.0, palette.border)
        };
        painter.rect_stroke(rect, 6, stroke, StrokeKind::Inside);
    }
    response
}

/// Applies `f` to the clip's cursor effects (`live`: part of a drag or color pick).
fn change(app: &mut EditorApp, id: ClipId, live: bool, f: impl FnOnce(&mut CursorEffects)) {
    if cursor_clips_from(app, &[id]).is_empty() {
        return;
    }
    if live {
        app.edit_clip_live("Cursor effect", id, |c| f(&mut c.cursor));
    } else {
        app.finish_live_edit();
        app.edit("Cursor effect", |p| {
            let r = p.timeline.find(id).ok_or(ct_model::EditError::NotFound)?;
            f(&mut p.timeline.tracks[r.track].clips[r.index].cursor);
            Ok(())
        });
    }
}

fn weak(ui: &mut Ui, label: &str, palette: &Palette) {
    ui.label(RichText::new(tr(label)).color(palette.text_weak));
}

/// The clip whose cursor effects the property rows edit.
struct Target<'a> {
    app: &'a mut EditorApp,
    id: ClipId,
    palette: &'a Palette,
}

/// Generic optional effect row: checkbox plus its controls when enabled.
fn optional<T: Copy + Default>(
    ui: &mut Ui,
    target: &mut Target,
    label: &str,
    value: Option<T>,
    set: fn(&mut CursorEffects, Option<T>),
    controls: impl FnOnce(&mut Ui, &mut T) -> bool,
) {
    crate::ui::direction::cells(
        ui,
        |ui| {
            weak(ui, label, target.palette);
        },
        |ui| {
            ui.horizontal(|ui| {
                let mut on = value.is_some();
                if crate::ui::widgets::row_checkbox(ui, &mut on, &tr(label)).changed() {
                    Command::optional(label, on).execute_on(target.app, &[target.id]);
                }
                if let Some(mut v) = value
                    && controls(ui, &mut v)
                {
                    change(target.app, target.id, true, |fx| set(fx, Some(v)));
                }
            });
        },
    );
}

pub fn properties(ui: &mut Ui, app: &mut EditorApp, id: ClipId, clip: &Clip, palette: &Palette) {
    let fx = clip.cursor.clone();
    Grid::new(("cursor_fx", id))
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show_in_direction(ui, |ui| {
            crate::ui::direction::cells(
                ui,
                |ui| {
                    weak(ui, "cursor-show", palette);
                },
                |ui| {
                    let mut shown = !fx.hidden;
                    if crate::ui::widgets::row_checkbox(ui, &mut shown, &tr("cursor-show"))
                        .changed()
                    {
                        (if shown { Command::Show } else { Command::Hide }).execute_on(app, &[id]);
                    }
                },
            );

            weak(ui, "cursor-size", palette);
            let mut size = fx.scale * 100.0;
            if ui
                .add(Slider::new(&mut size, 25.0..=400.0).suffix(" %"))
                .changed()
            {
                change(app, id, true, |f| f.scale = size / 100.0);
            }
            ui.end_row();

            crate::ui::direction::cells(
                ui,
                |ui| {
                    weak(ui, "cursor-smoothing", palette);
                },
                |ui| {
                    let mut smoothing = fx.smoothing * 100.0;
                    if ui
                        .add(Slider::new(&mut smoothing, 0.0..=100.0).suffix(" %"))
                        .changed()
                    {
                        change(app, id, true, |f| f.smoothing = smoothing / 100.0);
                    }
                },
            );

            let mut target = Target { app, id, palette };
            optional(
                ui,
                &mut target,
                "cursor-highlight",
                fx.highlight,
                |f, v| f.highlight = v,
                |ui, h: &mut CursorHighlight| {
                    crate::ui::widgets::color_button(ui, &mut h.color, &tr("prop-color")).changed()
                        | ui.add(Slider::new(&mut h.radius, 8.0..=200.0).suffix(" px"))
                            .changed()
                },
            );
            optional(
                ui,
                &mut target,
                "cursor-spotlight",
                fx.spotlight,
                |f, v| f.spotlight = v,
                |ui, s: &mut CursorSpotlight| {
                    let mut dim = s.dim * 100.0;
                    let changed = ui
                        .add(Slider::new(&mut s.radius, 20.0..=600.0).suffix(" px"))
                        .changed()
                        | ui.add(Slider::new(&mut dim, 0.0..=100.0).suffix(" %"))
                            .changed();
                    s.dim = dim / 100.0;
                    changed
                },
            );
            optional(
                ui,
                &mut target,
                "cursor-magnify",
                fx.magnify,
                |f, v| f.magnify = v,
                |ui, m: &mut CursorMagnify| {
                    ui.add(Slider::new(&mut m.radius, 20.0..=400.0).suffix(" px"))
                        .changed()
                        | ui.add(Slider::new(&mut m.zoom, 1.2..=6.0).suffix("×"))
                            .changed()
                },
            );
            optional(
                ui,
                &mut target,
                "cursor-clicks",
                fx.clicks,
                |f, v| f.clicks = v,
                |ui, c: &mut ClickRings| {
                    crate::ui::widgets::color_button(ui, &mut c.left, &tr("cursor-left-click"))
                        .on_hover_text(tr("cursor-left-click"))
                        .changed()
                        | crate::ui::widgets::color_button(
                            ui,
                            &mut c.right,
                            &tr("cursor-right-click"),
                        )
                        .on_hover_text(tr("cursor-right-click"))
                        .changed()
                        | ui.add(Slider::new(&mut c.radius, 10.0..=150.0).suffix(" px"))
                            .changed()
                },
            );
            if let Some(mut clicks) = fx.clicks {
                crate::ui::direction::cells(
                    ui,
                    |ui| {
                        weak(ui, "cursor-click-style", palette);
                    },
                    |ui| {
                        let before = clicks.style;
                        let response = egui::ComboBox::from_id_salt(("click-style", id))
                            .selected_text(tr(match clicks.style {
                                ClickStyle::Rings => "cursor-click-style-rings",
                                ClickStyle::Target => "cursor-click-target",
                            }))
                            .show_choices(ui, |ui| {
                                ui.selectable_value(
                                    &mut clicks.style,
                                    ClickStyle::Rings,
                                    tr("cursor-click-style-rings"),
                                );
                                ui.selectable_value(
                                    &mut clicks.style,
                                    ClickStyle::Target,
                                    tr("cursor-click-target"),
                                );
                            })
                            .response;
                        crate::ui::widgets::accessible_name(&response, &tr("cursor-click-style"));
                        if clicks.style != before {
                            Command::Feedback(match clicks.style {
                                ClickStyle::Rings => ClickFeedback::Rings,
                                ClickStyle::Target => ClickFeedback::Target,
                            })
                            .execute_on(target.app, &[id]);
                        }
                    },
                );
            }
            optional(
                ui,
                &mut target,
                "cursor-click-sound",
                fx.click_sound,
                |cursor, sound| cursor.click_sound = sound,
                |ui, sound: &mut ClickSound| {
                    let mut percent = sound.volume * 100.0;
                    let response = ui.add(Slider::new(&mut percent, 0.0..=200.0).suffix(" %"));
                    crate::ui::widgets::accessible_name(
                        &response,
                        &tr("cursor-click-sound-volume"),
                    );
                    sound.volume = percent / 100.0;
                    response.changed()
                },
            );
        });
}
