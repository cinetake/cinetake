//! Audio effects drawer and the audio rows of the clip properties: fades, pitch,
//! channel mapping and the clip's effects with their settings.

use crate::ui::direction::GridExt as _;
use crate::ui::widgets::ComboBoxExt as _;
use std::time::Duration;

use ct_engine::audio_analysis::AnalysisKey;
use ct_i18n::tr;
use ct_model::audio::{
    ChannelMode, Compressor, Equalizer, Leveling, Limiter, NoiseRemoval, Normalize, gain_to_db,
};
use ct_model::timeline::MAX_PITCH;
use ct_model::{Clip, ClipId, EditError, Time};
use egui::{DragValue, Grid, RichText, Sense, Slider, StrokeKind, Ui, vec2};
use egui_phosphor::regular as icon;

use crate::app::EditorApp;
use crate::theme::{Palette, brand};
pub mod commands;

/// Length of fades added from the drawer (at most half the clip).
const DEFAULT_FADE: Time = Time::from_millis(1000);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioPreset {
    NoiseRemoval,
    /// Voice cleanup: rumble high-pass and tone bands.
    Equalizer,
    Leveling,
    Normalize,
    Compressor,
    Limiter,
    FadeIn,
    FadeOut,
    /// Lowers the tracks of the selected clips while other tracks play speech.
    Ducking,
}

impl AudioPreset {
    pub const ALL: [AudioPreset; 9] = [
        AudioPreset::NoiseRemoval,
        AudioPreset::Equalizer,
        AudioPreset::Leveling,
        AudioPreset::Normalize,
        AudioPreset::Compressor,
        AudioPreset::Limiter,
        AudioPreset::Ducking,
        AudioPreset::FadeIn,
        AudioPreset::FadeOut,
    ];

    fn icon(self) -> &'static str {
        match self {
            AudioPreset::NoiseRemoval => icon::BROOM,
            AudioPreset::Equalizer => icon::EQUALIZER,
            AudioPreset::Leveling => icon::GAUGE,
            AudioPreset::Normalize => icon::ARROWS_VERTICAL,
            AudioPreset::Compressor => icon::ARROWS_IN_LINE_VERTICAL,
            AudioPreset::Limiter => icon::ARROW_LINE_UP,
            AudioPreset::FadeIn => icon::TREND_UP,
            AudioPreset::FadeOut => icon::TREND_DOWN,
            AudioPreset::Ducking => icon::MUSIC_NOTES_MINUS,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AudioPreset::NoiseRemoval => "audio-noise-removal",
            AudioPreset::Equalizer => "audio-equalizer",
            AudioPreset::Leveling => "audio-leveling",
            AudioPreset::Normalize => "audio-normalize",
            AudioPreset::Compressor => "audio-compressor",
            AudioPreset::Limiter => "audio-limiter",
            AudioPreset::FadeIn => "audio-fade-in",
            AudioPreset::FadeOut => "audio-fade-out",
            AudioPreset::Ducking => "audio-ducking",
        }
    }

    /// Frozen groups retain their audio sources but do not play audio.
    pub fn fits(self, clip: &Clip) -> bool {
        clip.source.has_audio() && !clip.is_still()
    }

    /// Applies the preset to one clip (ducking belongs to the clip's track).
    fn apply(self, clip: &mut Clip) {
        let fx = &mut clip.audio.effects;
        let fade = DEFAULT_FADE.min(clip.duration / 2);
        match self {
            AudioPreset::NoiseRemoval => fx.noise_removal = Some(NoiseRemoval::default()),
            // Existing settings stay (applying it again changes nothing).
            AudioPreset::Equalizer => {
                fx.equalizer.get_or_insert_with(Equalizer::default);
            }
            // Leveling and normalization both set the clip's level: one replaces the other.
            AudioPreset::Leveling => {
                fx.leveling = Some(Leveling::default());
                fx.normalize = None;
            }
            AudioPreset::Normalize => {
                fx.normalize = Some(Normalize::default());
                fx.leveling = None;
            }
            AudioPreset::Compressor => fx.compressor = Some(Compressor::default()),
            AudioPreset::Limiter => fx.limiter = Some(Limiter::default()),
            AudioPreset::FadeIn => clip.audio.fade_in = fade,
            AudioPreset::FadeOut => clip.audio.fade_out = fade,
            AudioPreset::Ducking => {}
        }
    }
}

/// Selected, unlocked clips that can use the preset.
fn audio_clips(app: &EditorApp, preset: AudioPreset) -> Vec<ClipId> {
    if app.is_focused_scope_locked() {
        return Vec::new();
    }
    app.state
        .selection
        .iter()
        .copied()
        .filter(|id| {
            let timeline = &app.project().timeline;
            timeline.find(*id).is_some_and(|at| {
                let track = &timeline.tracks[at.track];
                !track.locked && preset.fits(&track.clips[at.index])
            })
        })
        .collect()
}

pub fn show(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    if ui.button(tr("align-audio")).clicked() {
        crate::alignment_review::open(app);
    }
    ui.label(
        RichText::new(tr("audio-fx-hint"))
            .small()
            .color(palette.text_weak),
    );
    ui.add_space(8.0);
    let gap = 8.0;
    let width = ((ui.available_width() - gap) / 2.0).floor();
    egui::ScrollArea::vertical().show(ui, |ui| {
        for pair in AudioPreset::ALL.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for preset in pair {
                    if tile(ui, *preset, vec2(width, 64.0), palette).clicked() {
                        apply_to_selection(app, *preset);
                    }
                }
            });
            ui.add_space(gap);
        }
        crate::silence_review::show(ui, app);
    });
}

/// Applies `preset` to selected, unlocked clips that play audio as one undo step.
pub fn apply_to_selection(app: &mut EditorApp, preset: AudioPreset) {
    let ids = audio_clips(app, preset);
    if ids.is_empty() {
        app.notify(tr("audio-select-clips"), false);
        return;
    }
    app.edit("Audio effect", |p| {
        for id in &ids {
            let r = p.timeline.find(*id).ok_or(EditError::NotFound)?;
            let track = &mut p.timeline.tracks[r.track];
            if preset == AudioPreset::Ducking {
                track.ducking.get_or_insert_with(Default::default);
            } else {
                preset.apply(&mut track.clips[r.index]);
            }
        }
        Ok(())
    });
}

fn tile(ui: &mut Ui, preset: AudioPreset, size: egui::Vec2, palette: &Palette) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let label = tr(preset.label());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let hovered = response.hovered();
        painter.rect_filled(rect, 6, palette.tab_hover);
        painter.text(
            rect.center_top() + vec2(0.0, 20.0),
            egui::Align2::CENTER_CENTER,
            preset.icon(),
            egui::FontId::proportional(22.0),
            if hovered {
                brand::ACCENT_HOVER
            } else {
                palette.text
            },
        );
        // Longer translations wrap onto a second line.
        let mut job = egui::text::LayoutJob::simple(
            label,
            egui::FontId::proportional(12.0),
            palette.text,
            rect.width() - 8.0,
        );
        job.halign = egui::Align::Center;
        job.wrap.max_rows = 2;
        let galley = painter.layout_job(job);
        let top = if galley.rows.len() > 1 {
            rect.top() + 34.0
        } else {
            rect.bottom() - 20.0
        };
        painter.galley(egui::pos2(rect.center().x, top), galley, palette.text);
        let stroke = if hovered {
            egui::Stroke::new(1.5, brand::ACCENT_HOVER)
        } else {
            egui::Stroke::new(1.0, palette.border)
        };
        painter.rect_stroke(rect, 6, stroke, StrokeKind::Inside);
    }
    response
}

/// Applies `f` to the clip (`live`: part of a drag).
fn change(app: &mut EditorApp, id: ClipId, live: bool, f: impl FnOnce(&mut Clip)) {
    if live {
        app.edit_clip_live("Audio effect", id, f);
    } else {
        app.edit("Audio effect", |p| {
            let r = p.timeline.find(id).ok_or(EditError::NotFound)?;
            f(&mut p.timeline.tracks[r.track].clips[r.index]);
            Ok(())
        });
    }
}

fn weak(ui: &mut Ui, label: &str, palette: &Palette) {
    ui.label(RichText::new(tr(label)).color(palette.text_weak));
}

/// Fade length row: seconds, at most the clip's length.
fn fade_row(
    ui: &mut Ui,
    app: &mut EditorApp,
    clip: &Clip,
    label: &str,
    length: Time,
    set: fn(&mut Clip, Time),
    palette: &Palette,
) {
    crate::ui::direction::cells(
        ui,
        |ui| {
            weak(ui, label, palette);
        },
        |ui| {
            let mut seconds = length.as_seconds() as f32;
            let max = clip.duration.as_seconds() as f32;
            if ui
                .add(
                    DragValue::new(&mut seconds)
                        .range(0.0..=max)
                        .speed(0.02)
                        .suffix(" s")
                        .max_decimals(2),
                )
                .changed()
            {
                let length = Time::from_seconds(seconds as f64).min(clip.duration);
                change(app, clip.id, true, |c| set(c, length));
            }
        },
    );
}

/// Pitch rows: the shift in semitones (a double-click resets it) and whether voices
/// keep their pitch at another speed (only meaningful when the clip plays at one).
fn pitch_rows(ui: &mut Ui, app: &mut EditorApp, clip: &Clip, palette: &Palette) {
    let id = clip.id;
    weak(ui, "audio-pitch", palette);
    let mut pitch = clip.audio.pitch;
    let response = ui
        .add(
            Slider::new(&mut pitch, -MAX_PITCH..=MAX_PITCH)
                .step_by(0.1)
                .custom_formatter(|v, _| {
                    ct_i18n::tr!(
                        "audio-semitones",
                        value = crate::ui::speed::semitones(v as f32)
                    )
                })
                .custom_parser(|text| {
                    let number = text.trim().trim_end_matches(|c: char| !c.is_ascii_digit());
                    number.replace(',', ".").parse().ok()
                }),
        )
        .on_hover_text(tr("audio-pitch-hint"));
    crate::ui::widgets::accessible_name(&response, &tr("audio-pitch"));
    // The rail only senses drags: double-clicks are read from the input. The first
    // click of one has moved the handle already (an undo step of its own), so the
    // time of each of the last two presses is remembered with the undo step before it.
    let presses = egui::Id::new(("pitch_presses", id));
    let now = ui.input(|i| i.time);
    if response.contains_pointer() && ui.input(|i| i.pointer.primary_pressed()) {
        let step = app.doc.editor.undo_id();
        ui.data_mut(|d| {
            let steps = d.get_temp_mut_or_default::<Vec<(f64, Option<u64>)>>(presses);
            steps.push((now, step));
            if steps.len() > 2 {
                steps.remove(0);
            }
        });
    }
    let double_clicked = response.double_clicked()
        || (response.contains_pointer()
            && ui.input(|i| {
                i.pointer
                    .button_double_clicked(egui::PointerButton::Primary)
            }));
    if double_clicked {
        // The steps since the press of the first click and the reset are one undo
        // step. That press lies at most a click and the double-click delay back.
        let window = ui.ctx().options(|o| {
            o.input_options.max_click_duration + o.input_options.max_double_click_delay
        });
        let since = ui
            .data(|d| d.get_temp::<Vec<(f64, Option<u64>)>>(presses))
            .and_then(|steps| steps.into_iter().find(|(time, _)| now - time <= window))
            .map_or(app.doc.editor.undo_id(), |(_, step)| step);
        commands::reset_pitch_gesture(app, since);
    } else if response.changed() {
        app.edit_clip_live("Change pitch", id, |c| c.audio.pitch = pitch);
    }
    ui.end_row();

    crate::ui::direction::cells(
        ui,
        |ui| {
            ui.label("");
        },
        |ui| {
            let mut keep = clip.audio.keep_pitch;
            let response = ui
                .add_enabled(
                    !clip.speed.is_normal(),
                    egui::Checkbox::new(&mut keep, tr("audio-keep-pitch")),
                )
                .on_hover_text(tr("audio-keep-pitch-hint"))
                .on_disabled_hover_text(tr("audio-keep-pitch-hint"));
            if response.changed() {
                (if keep {
                    commands::Command::KeepPitch
                } else {
                    commands::Command::AllowPitch
                })
                .execute(app);
            }
        },
    );
}

/// Heading row of an effect with its remove button.
fn effect_heading(ui: &mut Ui, app: &mut EditorApp, effect: commands::Effect) {
    let label = effect.label();
    let command = commands::Command::Remove(effect);
    ui.label(RichText::new(tr(label)).strong());
    ui.with_layout(crate::ui::direction::trailing(ui), |ui| {
        let button = egui::Button::new(RichText::new(icon::TRASH)).frame(false);
        let response = ui.add_enabled(command.enabled(app), button);
        crate::ui::widgets::accessible_name(&response, &command.label());
        if response.on_hover_text(command.label()).clicked() {
            command.execute(app);
        }
    });
    ui.end_row();
}

/// A slider row of an effect parameter; `true` when it changed.
fn slider(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
    palette: &Palette,
) -> bool {
    crate::ui::direction::cells(
        ui,
        |ui| {
            weak(ui, label, palette);
        },
        |ui| {
            // Times span several decades.
            let slider = Slider::new(value, range)
                .suffix(suffix)
                .max_decimals(1)
                .logarithmic(suffix == " ms");
            ui.add(slider).changed()
        },
    )
}

/// A slider row of an equalizer setting, named for assistive technology; `true` when
/// it changed. Frequencies span decades and use a logarithmic scale.
fn eq_slider(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
    enabled: bool,
    palette: &Palette,
) -> bool {
    crate::ui::direction::cells(
        ui,
        |ui| {
            weak(ui, label, palette);
        },
        |ui| {
            let hertz = suffix == " Hz";
            let slider = Slider::new(value, range)
                .suffix(suffix)
                .max_decimals(if hertz { 0 } else { 1 })
                .logarithmic(hertz);
            let response = ui.add_enabled(enabled, slider);
            crate::ui::widgets::accessible_name(&response, &tr(label));
            response.changed()
        },
    )
}

/// Rows of the voice equalizer: the rumble filter's switch and cutoff, then the gains
/// of the three bands and the frequency of the mid one. The switch is one undo step;
/// a slider drag is one too.
fn equalizer_rows(
    ui: &mut Ui,
    app: &mut EditorApp,
    id: ClipId,
    mut eq: Equalizer,
    palette: &Palette,
) {
    effect_heading(ui, app, commands::Effect::Equalizer);
    ui.label("");
    let mut high_pass = eq.high_pass;
    if ui
        .checkbox(&mut high_pass, tr("audio-eq-high-pass"))
        .on_hover_text(tr("audio-eq-high-pass-hint"))
        .changed()
    {
        eq.high_pass = high_pass;
        change(app, id, false, |c| c.audio.effects.equalizer = Some(eq));
    }
    ui.end_row();
    let gain = -Equalizer::MAX_GAIN_DB..=Equalizer::MAX_GAIN_DB;
    let changed = eq_slider(
        ui,
        "audio-eq-cutoff",
        &mut eq.high_pass_hz,
        Equalizer::HIGH_PASS_HZ,
        " Hz",
        eq.high_pass,
        palette,
    ) | eq_slider(
        ui,
        "audio-eq-low",
        &mut eq.low_db,
        gain.clone(),
        " dB",
        true,
        palette,
    ) | eq_slider(
        ui,
        "audio-eq-mid",
        &mut eq.mid_db,
        gain.clone(),
        " dB",
        true,
        palette,
    ) | eq_slider(
        ui,
        "audio-eq-mid-frequency",
        &mut eq.mid_hz,
        Equalizer::MID_HZ,
        " Hz",
        true,
        palette,
    ) | eq_slider(
        ui,
        "audio-eq-high",
        &mut eq.high_db,
        gain,
        " dB",
        true,
        palette,
    );
    if changed {
        let eq = eq.sanitized();
        change(app, id, true, |c| c.audio.effects.equalizer = Some(eq));
    }
}

/// Channel mapping row: which source channels play on the left and right. A choice is
/// one undo step ([`commands::Command::Channels`]).
fn channel_row(ui: &mut Ui, app: &mut EditorApp, clip: &Clip, palette: &Palette) {
    crate::ui::direction::cells(
        ui,
        |ui| {
            weak(ui, "audio-channels", palette);
        },
        |ui| {
            let current = clip.audio.channels;
            let mut picked = None;
            let combo = egui::ComboBox::from_id_salt(("audio_channels", clip.id))
                .selected_text(tr(commands::channel_label(current)))
                .show_choices(ui, |ui| {
                    for mode in ChannelMode::ALL {
                        if ui
                            .selectable_label(mode == current, tr(commands::channel_label(mode)))
                            .clicked()
                        {
                            picked = Some(mode);
                        }
                    }
                });
            crate::ui::widgets::accessible_name(&combo.response, &tr("audio-channels"));
            combo.response.on_hover_text(tr("audio-channels-hint"));
            if let Some(mode) = picked
                && mode != current
            {
                commands::Command::Channels(mode).execute(app);
            }
        },
    );
}

/// What leveling or normalization measured, and the gain it applies.
fn measurement_row(ui: &mut Ui, app: &EditorApp, clip: &Clip, palette: &Palette) {
    let Some(key) = AnalysisKey::of(app.project(), clip) else {
        return;
    };
    ui.label("");
    let text = match app.player.audio_analysis().get_or_request(&key) {
        None => {
            // The measurement runs in the background: look again shortly.
            ui.ctx().request_repaint_after(Duration::from_millis(250));
            tr("audio-measuring")
        }
        Some(loudness) => {
            let gain = loudness.gain_db(&clip.audio.effects);
            let measured = match (clip.audio.effects.leveling, loudness.integrated_lufs) {
                (Some(_), Some(lufs)) => Some(format!("{lufs:.1} LUFS")),
                (None, _) if loudness.peak > 0.0 => {
                    Some(format!("{:.1} dBFS", gain_to_db(loudness.peak)))
                }
                _ => None,
            };
            match measured {
                Some(value) => ct_i18n::tr!(
                    "audio-measured",
                    value = value,
                    gain = format!("{gain:+.1} dB")
                ),
                None => tr("audio-unmeasurable"),
            }
        }
    };
    ui.label(RichText::new(text).small().color(palette.text_weak));
    ui.end_row();
}

/// Fade and effect rows of a clip with audio (below its volume in the properties).
pub fn properties(ui: &mut Ui, app: &mut EditorApp, id: ClipId, clip: &Clip, palette: &Palette) {
    let fx = clip.audio.effects.clone();
    Grid::new(("clip_audio_fx", id))
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show_in_direction(ui, |ui| {
            fade_row(
                ui,
                app,
                clip,
                "audio-fade-in",
                clip.audio.fade_in,
                |c, t| c.audio.fade_in = t,
                palette,
            );
            fade_row(
                ui,
                app,
                clip,
                "audio-fade-out",
                clip.audio.fade_out,
                |c, t| c.audio.fade_out = t,
                palette,
            );
            pitch_rows(ui, app, clip, palette);
            channel_row(ui, app, clip, palette);

            if let Some(mut n) = fx.noise_removal {
                effect_heading(ui, app, commands::Effect::NoiseRemoval);
                let mut amount = n.amount * 100.0;
                if slider(ui, "audio-amount", &mut amount, 0.0..=100.0, " %", palette) {
                    n.amount = amount / 100.0;
                    change(app, id, true, |c| c.audio.effects.noise_removal = Some(n));
                }
            }
            if let Some(eq) = fx.equalizer {
                equalizer_rows(ui, app, id, eq, palette);
            }
            if let Some(mut l) = fx.leveling {
                effect_heading(ui, app, commands::Effect::Leveling);
                if slider(
                    ui,
                    "audio-target",
                    &mut l.target_lufs,
                    -36.0..=-6.0,
                    " LUFS",
                    palette,
                ) {
                    change(app, id, true, |c| c.audio.effects.leveling = Some(l));
                }
                measurement_row(ui, app, clip, palette);
            }
            if let Some(mut n) = fx.normalize {
                effect_heading(ui, app, commands::Effect::Normalize);
                if slider(
                    ui,
                    "audio-peak",
                    &mut n.peak_db,
                    -24.0..=0.0,
                    " dB",
                    palette,
                ) {
                    change(app, id, true, |c| c.audio.effects.normalize = Some(n));
                }
                measurement_row(ui, app, clip, palette);
            }
            if let Some(mut c) = fx.compressor {
                effect_heading(ui, app, commands::Effect::Compressor);
                let changed =
                    slider(
                        ui,
                        "audio-threshold",
                        &mut c.threshold_db,
                        -60.0..=0.0,
                        " dB",
                        palette,
                    ) | slider(ui, "audio-ratio", &mut c.ratio, 1.0..=20.0, ":1", palette)
                        | slider(ui, "audio-knee", &mut c.knee_db, 0.0..=24.0, " dB", palette)
                        | slider(
                            ui,
                            "audio-attack",
                            &mut c.attack_ms,
                            0.1..=200.0,
                            " ms",
                            palette,
                        )
                        | slider(
                            ui,
                            "audio-release",
                            &mut c.release_ms,
                            10.0..=2000.0,
                            " ms",
                            palette,
                        )
                        | slider(
                            ui,
                            "audio-makeup",
                            &mut c.makeup_db,
                            0.0..=24.0,
                            " dB",
                            palette,
                        );
                if changed {
                    change(app, id, true, |clip| {
                        clip.audio.effects.compressor = Some(c)
                    });
                }
            }
            if let Some(mut l) = fx.limiter {
                effect_heading(ui, app, commands::Effect::Limiter);
                let changed = slider(
                    ui,
                    "audio-ceiling",
                    &mut l.ceiling_db,
                    -24.0..=0.0,
                    " dB",
                    palette,
                ) | slider(
                    ui,
                    "audio-release",
                    &mut l.release_ms,
                    1.0..=1000.0,
                    " ms",
                    palette,
                );
                if changed {
                    change(app, id, true, |clip| clip.audio.effects.limiter = Some(l));
                }
            }
        });
    if fx.is_empty() {
        ui.label(
            RichText::new(tr("audio-no-effects"))
                .small()
                .color(palette.text_weak),
        );
    }
}

#[cfg(test)]
mod channel_eq_tests;

#[cfg(test)]
mod tests {
    use crate::app::tests::{TestHarness, app, double_click_at, harness, media_clip, secs};
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn a_double_click_on_the_pitch_slider_resets_the_pitch() {
        let mut h = harness();
        let id = media_clip(&mut h, secs(6.0), true);
        let pitch = |h: &mut TestHarness| app(h).project().timeline.clip(id).unwrap().audio.pitch;
        h.get_by_role_and_label(Role::Slider, "Pitch")
            .scroll_to_me();
        h.run();
        // Near the handle at +3, on the rail further left, and on the value.
        for at in ["handle", "rail", "value"] {
            app(&mut h)
                .edit("Pitch", |p| {
                    let r = p.timeline.find(id).ok_or(ct_model::EditError::NotFound)?;
                    p.timeline.tracks[r.track].clips[r.index].audio.pitch = 3.0;
                    Ok(())
                })
                .unwrap();
            h.run();
            let rail = h.get_by_role_and_label(Role::Slider, "Pitch").rect();
            let pos = match at {
                "handle" => egui::pos2(rail.left() + rail.width() * 0.625, rail.center().y),
                "rail" => egui::pos2(rail.left() + rail.width() * 0.2, rail.center().y),
                _ => h
                    .get_by(|n| {
                        n.role() == Role::SpinButton && n.value().as_deref() == Some("+3 st")
                    })
                    .rect()
                    .center(),
            };
            double_click_at(&mut h, pos);
            h.run();
            assert_eq!(pitch(&mut h), 0.0, "double-click on the {at}");
            // The click that moved the handle and the reset are one undo step.
            let a = app(&mut h);
            a.finish_live_edit();
            assert_eq!(a.doc.editor.undo_label(), Some("Change pitch"), "{at}");
            a.doc.editor.undo();
            assert_eq!(
                pitch(&mut h),
                3.0,
                "undo after the double-click on the {at}"
            );
            assert_eq!(app(&mut h).doc.editor.undo_label(), Some("Pitch"), "{at}");
        }
    }
}
