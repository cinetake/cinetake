//! Right side: contextual properties of the selection.
//!
//! Values show the state at the playhead. Editing an animated property creates or
//! updates a keyframe there; the ◆ button adds or removes a keyframe explicitly.

use crate::ui::direction::GridExt as _;
use crate::ui::direction::ShowMirrored as _;
use ct_i18n::tr;
use ct_model::{Clip, ClipId, ClipSource, Time};
use egui::{DragValue, Frame, Grid, Margin, RichText, ScrollArea, Stroke, Ui};
use egui_phosphor::regular as icon;

use crate::app::EditorApp;
use crate::theme::{Palette, brand};

pub mod commands;
pub mod crop;
pub(crate) mod snapshot;

pub fn show(ui: &mut Ui, app: &mut EditorApp) {
    snapshot::retire(app);
    let palette = Palette::of(ui);
    crate::ui::direction::end_panel(ui.ctx(), "properties")
        .resizable(true)
        .default_size(300.0)
        .min_size(240.0)
        .max_size(560.0)
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::symmetric(12, 10))
                .stroke(Stroke::new(1.0, palette.border)),
        )
        .show_mirrored(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(icon::SLIDERS)
                        .size(18.0)
                        .color(palette.accent),
                );
                ui.label(RichText::new(tr("panel-properties")).size(15.0).strong());
            });
            ui.add_space(6.0);
            match app.state.selection.clone().as_slice() {
                [] => crate::ui::project_props::show(ui, app, &palette),
                [id] => {
                    ScrollArea::vertical().show(ui, |ui| clip_properties(ui, app, *id, &palette));
                }
                many => {
                    ui.label(ct_i18n::tr!(
                        "prop-selected-clips",
                        count = many.len() as i64
                    ));
                }
            }
        });
}

/// Which property a row edits.
#[derive(Clone, Copy)]
enum Prop {
    PositionX,
    PositionY,
    Scale,
    Rotation,
    Opacity,
    Volume,
}

impl Prop {
    fn label(self) -> &'static str {
        match self {
            Prop::PositionX => "X",
            Prop::PositionY => "Y",
            Prop::Scale => "prop-scale",
            Prop::Rotation => "prop-rotation",
            Prop::Opacity => "prop-opacity",
            Prop::Volume => "prop-volume",
        }
    }

    /// Displayed value at clip-local time `t` (percent for ratios).
    fn get(self, clip: &Clip, t: Time) -> f32 {
        let tr = &clip.transform;
        match self {
            Prop::PositionX => tr.position.at(t)[0],
            Prop::PositionY => tr.position.at(t)[1],
            Prop::Scale => tr.scale.at(t) * 100.0,
            Prop::Rotation => tr.rotation.at(t),
            Prop::Opacity => tr.opacity.at(t) * 100.0,
            Prop::Volume => clip.audio.volume.at(t) * 100.0,
        }
    }

    fn set(self, clip: &mut Clip, t: Time, v: f32) {
        let tr = &mut clip.transform;
        match self {
            Prop::PositionX => {
                let p = tr.position.at(t);
                tr.position.set_at(t, [v, p[1]], false);
            }
            Prop::PositionY => {
                let p = tr.position.at(t);
                tr.position.set_at(t, [p[0], v], false);
            }
            Prop::Scale => tr.scale.set_at(t, (v / 100.0).max(0.01), false),
            Prop::Rotation => tr.rotation.set_at(t, v, false),
            Prop::Opacity => tr.opacity.set_at(t, (v / 100.0).clamp(0.0, 1.0), false),
            Prop::Volume => clip
                .audio
                .volume
                .set_at(t, (v / 100.0).clamp(0.0, 4.0), false),
        }
    }

    fn channel(self) -> commands::Property {
        match self {
            Prop::PositionX | Prop::PositionY => commands::Property::Position,
            Prop::Scale => commands::Property::Scale,
            Prop::Rotation => commands::Property::Rotation,
            Prop::Opacity => commands::Property::Opacity,
            Prop::Volume => commands::Property::Volume,
        }
    }

    fn speed_and_range(self) -> (f64, std::ops::RangeInclusive<f64>, &'static str) {
        match self {
            Prop::PositionX | Prop::PositionY => (1.0, -100_000.0..=100_000.0, " px"),
            Prop::Scale => (0.5, 1.0..=2000.0, " %"),
            Prop::Rotation => (0.5, -3600.0..=3600.0, "°"),
            Prop::Opacity => (0.5, 0.0..=100.0, " %"),
            Prop::Volume => (0.5, 0.0..=400.0, " %"),
        }
    }
}

fn clip_properties(ui: &mut Ui, app: &mut EditorApp, id: ClipId, palette: &Palette) {
    let Some(r) = app.project().timeline.find(id) else {
        return;
    };
    let Some(clip) = snapshot::get(app, id) else {
        return;
    };
    let rate = app.frame_rate();
    let media = clip
        .source
        .media_id()
        .and_then(|m| app.project().media(m))
        .cloned();
    let name = clip
        .name
        .clone()
        .or_else(|| media.as_ref().map(|m| m.name.clone()))
        .or_else(|| match &clip.source {
            ClipSource::Annotation(a) => Some(crate::ui::annotation_props::annotation_label(a)),
            ClipSource::Background(bg) => Some(crate::ui::backgrounds::label(bg)),
            ClipSource::Svg(artwork) => Some(artwork.name.clone()),
            ClipSource::Lottie(artwork) => Some(artwork.name.clone()),
            ClipSource::Group(_) => Some(tr("group-default-name")),
            _ => None,
        })
        .unwrap_or_else(|| tr("prop-clip"));
    let local = app.local_time(&clip);

    let heading = ui.label(RichText::new(&name).strong());
    if ui.is_rect_visible(heading.rect) && app.fonts.needs_cjk_for_text(&name) {
        app.fonts
            .ensure_cjk(ui.ctx(), app.settings.effective_language());
    }
    crate::ui::groups::properties(ui, app, &clip);
    ui.add_space(4.0);
    Grid::new("clip_info")
        .num_columns(2)
        .spacing([12.0, 4.0])
        .show_in_direction(ui, |ui| {
            // Right to left, the labels take the right column.
            use crate::ui::direction::cells;
            let row = |ui: &mut Ui, label: &str, value: String| {
                cells(
                    ui,
                    |ui| {
                        ui.label(RichText::new(tr(label)).color(palette.text_weak));
                    },
                    |ui| {
                        ui.label(RichText::new(value).monospace());
                    },
                );
            };
            if let Some(media) = &media {
                cells(
                    ui,
                    |ui| {
                        ui.label(RichText::new(tr("prop-source")).color(palette.text_weak));
                    },
                    |ui| {
                        ui.label(&media.name)
                            .on_hover_text(media.path.display().to_string());
                    },
                );
            }
            row(ui, "prop-track", (r.track + 1).to_string());
            row(ui, "prop-start", clip.start.timecode(rate));
            row(ui, "prop-duration", clip.duration.timecode(rate));
            if clip.source_len.is_some() {
                row(ui, "prop-media-in", clip.source_in.timecode(rate));
            }
        });
    // Selection information and group navigation stay available above this point.
    if app.is_focused_scope_locked() || app.project().timeline.tracks[r.track].locked {
        ui.disable();
    }
    super::audio_stream::show(ui, app, "properties");
    crate::custom_color::properties(ui, app, &clip);
    if clip.can_change_speed() {
        crate::ui::speed::section(ui, app, id, &clip, palette);
    } else if clip.is_still() {
        crate::ui::speed::freeze_section(ui, app, id, &clip, palette);
    }

    // What a background shows matters more than where it is: first.
    if let ClipSource::Background(bg) = &clip.source {
        crate::ui::backgrounds::properties(ui, app, id, bg, palette);
    }
    if let ClipSource::Svg(artwork) = &clip.source {
        crate::svg_artwork::properties(ui, app, id, artwork);
    }
    if let ClipSource::Lottie(artwork) = &clip.source {
        crate::lottie_artwork::properties(ui, app, id, artwork);
    }
    if clip.source.has_video() {
        section(ui, icon::FRAME_CORNERS, "prop-transform");
        Grid::new("clip_transform")
            .num_columns(3)
            .spacing([8.0, 6.0])
            .show_in_direction(ui, |ui| {
                for prop in [
                    Prop::PositionX,
                    Prop::PositionY,
                    Prop::Scale,
                    Prop::Rotation,
                    Prop::Opacity,
                ] {
                    property_row(ui, app, id, &clip, local, prop, palette);
                }
            });
        match &clip.source {
            ClipSource::Annotation(a) => {
                crate::ui::annotation_props::show(ui, app, id, a, palette);
            }
            _ => {
                section(ui, icon::CROP, "prop-crop");
                crop::show(ui, app, id, &clip, local);
                crate::ui::visual_fx_props::show(ui, app, id, &clip, palette);
            }
        }
        crate::ui::mattes::show(ui, app, &clip);
        section(ui, icon::SWAP, "prop-transitions");
        crate::ui::transitions::properties(ui, app, id, &clip, palette);
        crate::ui::behaviors::properties(ui, app, &clip);
        if crate::ui::cursor_effects::has_cursor_data(app, &clip) {
            section(ui, icon::CURSOR, "prop-cursor");
            crate::ui::cursor_effects::properties(ui, app, id, &clip, palette);
        }
    }
    if clip.source.has_audio() {
        section(ui, icon::SPEAKER_HIGH, "prop-audio");
        Grid::new("clip_audio")
            .num_columns(3)
            .spacing([8.0, 6.0])
            .show_in_direction(ui, |ui| {
                property_row(ui, app, id, &clip, local, Prop::Volume, palette);
            });
        crate::ui::audio_fx::properties(ui, app, id, &clip, palette);
    }
    crate::ui::markers::properties(ui, app, id);
    ui.add_space(10.0);
    if ui
        .button(format!(
            "{}  {}",
            icon::ARROW_COUNTER_CLOCKWISE,
            tr("prop-reset")
        ))
        .on_hover_text(tr("prop-reset-hint"))
        .clicked()
    {
        commands::Command::Reset.execute(app);
    }
}

/// Heading of a properties section.
pub(crate) fn section(ui: &mut Ui, glyph: &str, label: &str) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(glyph).color(brand::ACCENT_HOVER));
        ui.label(RichText::new(tr(label)).strong());
    });
    ui.separator();
}

fn property_row(
    ui: &mut Ui,
    app: &mut EditorApp,
    id: ClipId,
    clip: &Clip,
    local: Time,
    prop: Prop,
    palette: &Palette,
) {
    // Label, value and keyframe button; right to left the label takes the right column.
    let cells = if crate::ui::direction::is_rtl(ui.ctx()) {
        [Cell::Key, Cell::Value, Cell::Label]
    } else {
        [Cell::Label, Cell::Value, Cell::Key]
    };
    for cell in cells {
        match cell {
            Cell::Label => property_label(ui, prop, palette),
            Cell::Value => property_value(ui, app, id, clip, local, prop),
            Cell::Key => property_key(ui, app, clip, local, prop, palette),
        }
    }
    ui.end_row();
}

/// Cells of a property row.
enum Cell {
    Label,
    Value,
    Key,
}

fn property_label(ui: &mut Ui, prop: Prop, palette: &Palette) {
    let label = prop.label();
    let text = if label.len() == 1 {
        label.to_owned()
    } else {
        tr(label)
    };
    ui.label(RichText::new(text).color(palette.text_weak));
}

fn property_value(
    ui: &mut Ui,
    app: &mut EditorApp,
    id: ClipId,
    clip: &Clip,
    local: Time,
    prop: Prop,
) {
    let mut value = prop.get(clip, local);
    let (speed, range, suffix) = prop.speed_and_range();
    let response = ui.add(
        DragValue::new(&mut value)
            .speed(speed)
            .range(range)
            .suffix(suffix)
            .max_decimals(1),
    );
    if response.changed() {
        app.edit_clip_live("Change property", id, |c| prop.set(c, local, value));
    }
}

fn property_key(
    ui: &mut Ui,
    app: &mut EditorApp,
    clip: &Clip,
    local: Time,
    prop: Prop,
    palette: &Palette,
) {
    let has_key = prop.channel().has_key(clip, local);
    let color = if has_key {
        brand::ACCENT_HOVER
    } else {
        palette.text_weak
    };
    let command = if has_key {
        commands::Command::RemoveKey(prop.channel())
    } else {
        commands::Command::AddKey(prop.channel())
    };
    let tooltip = if matches!(prop, Prop::PositionX | Prop::PositionY) {
        ct_i18n::tr!(
            "palette-property-axis-key",
            command = command.label(),
            axis = prop.label()
        )
    } else {
        command.label()
    };
    let diamond = egui::Button::new(RichText::new(icon::DIAMOND).color(color)).frame(false);
    let response = ui.add_enabled(command.enabled(app), diamond);
    crate::ui::widgets::accessible_name(&response, &tooltip);
    if response.on_hover_text(tooltip).clicked() {
        command.execute(app);
    }
}
