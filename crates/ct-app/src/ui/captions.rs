//! Caption list, text styling and subtitle interchange in the left tool drawer.

use crate::ui::widgets::ComboBoxExt as _;
use ct_i18n::tr;
use ct_model::captions::{Caption, CaptionFormat, CaptionId};
use ct_model::{EditError, Time};
use egui::{ComboBox, DragValue, RichText, ScrollArea, TextEdit, Ui};

use crate::app::EditorApp;
use crate::theme::Palette;
use crate::ui::widgets::accessible_name;

mod animation;
pub mod commands;
pub mod fade_durations;
pub mod lane;
mod list;
mod motion;
pub mod typewriter_duration;

#[derive(Debug, Default)]
pub struct State {
    pub selected: Option<CaptionId>,
    pub drag: Option<lane::Drag>,
    reveal: Option<list::Reveal>,
    pub typewriter_duration: Option<typewriter_duration::Draft>,
}

impl State {
    pub(crate) fn cancel_reveal(&mut self) {
        self.reveal = None;
    }
}

/// A selection transition discards a draft even when it returns before a UI pass.
pub fn select(app: &mut EditorApp, selected: Option<CaptionId>) {
    if app.state.timeline.captions.selected != selected {
        fade_durations::cancel(app);
        typewriter_duration::cancel(app);
        app.state.timeline.captions.cancel_reveal();
        if let Some(id) = selected {
            list::request(app, id);
        }
    }
    app.state.timeline.captions.selected = selected;
}

pub fn add(app: &mut EditorApp, at: Time) {
    let id = app.edit("Add caption", |p| {
        Ok(p.timeline
            .captions
            .add(at, at + Time::from_millis(2000), tr("cap-sample")))
    });
    if let Some(id) = id {
        select(app, Some(id));
    }
}

/// Shared import command used by the file picker and the headless UI smoke test.
/// Like the file export, the document is at root time and holds every output cue,
/// so it replaces the root lane and the visible grouped cues in one root step, also
/// while a group is open. A group on a locked track stays read-only, like its
/// palette entry: its tab refuses the import.
pub fn import_text(
    app: &mut EditorApp,
    text: &str,
    format: CaptionFormat,
) -> Result<(), ct_model::captions::CaptionError> {
    let captions = ct_model::captions::CaptionTrack::parse(text, format)?;
    // The imported cues live in the root lane; an open group shows none of them.
    let selected = captions
        .cues
        .first()
        .map(|c| c.id)
        .filter(|_| app.doc.editor.path().is_empty());
    let scope_locked = app.is_focused_scope_locked();
    if app
        .edit_root("Import captions", |p| {
            if scope_locked {
                return Err(EditError::Locked);
            }
            ct_engine::captions::replace_file_track(p, captions)
        })
        .is_some()
    {
        app.state.timeline.captions.cancel_reveal();
        select(app, selected);
    }
    Ok(())
}

pub fn import_dialog(app: &mut EditorApp) {
    app.finish_live_edit();
    if let Some(path) = rfd::FileDialog::new()
        .add_filter(tr("cap-files"), &["srt", "vtt"])
        .pick_file()
    {
        let format = if path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("vtt"))
        {
            CaptionFormat::WebVtt
        } else {
            CaptionFormat::Srt
        };
        // Windows tools often save subtitles as UTF-16 or in an ANSI code page.
        match std::fs::read(&path)
            .map(|bytes| ct_model::captions::decode_text(&bytes))
            .map_err(|e| e.to_string())
            .and_then(|text| import_text(app, &text, format).map_err(|e| e.to_string()))
        {
            Ok(()) => {
                app.state.active_tool = super::tools::Tool::Captions;
                app.settings.show_tools = true;
            }
            Err(err) => app.notify(format!("{}: {err}", tr("cap-import-error")), true),
        }
    }
}

pub fn export_dialog(app: &mut EditorApp, format: CaptionFormat) {
    app.finish_live_edit();
    let extension = match format {
        CaptionFormat::Srt => "srt",
        CaptionFormat::WebVtt => "vtt",
    };
    if let Some(path) = rfd::FileDialog::new()
        .add_filter(tr("cap-files"), &[extension])
        .set_file_name(format!("captions.{extension}"))
        .save_file()
    {
        crate::caption_notices::export_file(app, format, &path);
    }
}

fn change(app: &mut EditorApp, id: CaptionId, live: bool, edit: impl FnOnce(&mut Caption)) {
    let apply = |p: &mut ct_model::Project| {
        let caption = p.timeline.captions.cue_mut(id).ok_or(EditError::NotFound)?;
        edit(caption);
        p.timeline.captions.sort();
        Ok(())
    };
    if live {
        app.edit_project_live("Edit caption", apply);
    } else {
        app.edit("Edit caption", apply);
    }
}

pub fn show(ui: &mut Ui, app: &mut EditorApp, palette: &Palette) {
    crate::transcription_review::show(ui, app);
    crate::ui::camera::captions_follow(ui, app);
    ui.horizontal_wrapped(|ui| {
        if ui.button(tr("cap-add")).clicked() {
            add(app, app.state.playhead);
        }
        if ui.button(tr("cap-import")).clicked() {
            import_dialog(app);
        }
        for (format, key) in [
            (CaptionFormat::Srt, "cap-export-srt"),
            (CaptionFormat::WebVtt, "cap-export-vtt"),
        ] {
            if ui.button(tr(key)).clicked() {
                export_dialog(app, format);
            }
        }
    });
    ui.label(
        RichText::new(tr("cap-timeline-hint"))
            .small()
            .color(palette.text_weak),
    );
    ui.separator();
    list::show(ui, app);
    let Some(cue) = app
        .state
        .timeline
        .captions
        .selected
        .and_then(|id| app.project().timeline.captions.cue(id))
        .cloned()
    else {
        return;
    };
    ui.separator();
    ScrollArea::vertical()
        .id_salt("caption_properties")
        .show(ui, |ui| {
            // A group on a locked track can be opened, but its cues are read-only.
            if app.is_focused_scope_locked() {
                ui.disable();
            }
            animation::show(ui, app, &cue);
            let mut text = cue.text.clone();
            let response = ui.add(
                TextEdit::multiline(&mut text)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
            accessible_name(&response, &tr("cap-text"));
            // Check the edited buffer as well: the first CJK paste must schedule
            // its font pass without requiring another input event.
            if ui.is_rect_visible(response.rect) && app.fonts.needs_cjk_for_text(&text) {
                app.fonts
                    .ensure_cjk(ui.ctx(), app.settings.effective_language());
            }
            if response.changed() {
                change(app, cue.id, true, |cue| cue.text = text);
            }
            if response.lost_focus() {
                app.finish_live_edit();
            }
            for (key, value, is_start) in
                [("cap-start", cue.start, true), ("cap-end", cue.end, false)]
            {
                let mut seconds = value.as_seconds();
                ui.horizontal(|ui| {
                    ui.label(tr(key));
                    let response = ui.add(
                        DragValue::new(&mut seconds)
                            .speed(0.01)
                            .range(0.0..=1_000_000.0)
                            .fixed_decimals(3),
                    );
                    accessible_name(&response, &tr(key));
                    if response.changed() {
                        change(app, cue.id, true, |cue| {
                            let t = Time::from_seconds(seconds);
                            if is_start {
                                let start = t.min(cue.end - Time::from_millis(1));
                                let delta = cue.start - start;
                                for curve in cue.visual_curves_mut() {
                                    curve.shift(delta);
                                }
                                cue.start = start;
                            } else {
                                cue.end = t.max(cue.start + Time::from_millis(1));
                            }
                        });
                    }
                });
            }
            animation::show_typewriter(ui, app, &cue);
            ui.horizontal(|ui| {
                ui.label(tr("cap-font"));
                let mut font = cue.style.text.font.clone();
                let response = ui.text_edit_singleline(&mut font);
                accessible_name(&response, &tr("cap-font"));
                if response.changed() {
                    change(app, cue.id, true, |c| c.style.text.font = font);
                }
                if response.lost_focus() {
                    app.finish_live_edit();
                }
            });
            for (key, value, size) in [
                ("cap-size", cue.style.text.size, true),
                ("cap-margin", cue.style.margin, false),
            ] {
                let mut value = value;
                ui.horizontal(|ui| {
                    ui.label(tr(key));
                    let response = ui.add(DragValue::new(&mut value).range(if size {
                        8.0..=300.0
                    } else {
                        0.0..=1000.0
                    }));
                    accessible_name(&response, &tr(key));
                    if response.changed() {
                        change(app, cue.id, true, |c| {
                            if size {
                                c.style.text.size = value
                            } else {
                                c.style.margin = value
                            }
                        });
                    }
                });
            }
            ui.horizontal(|ui| {
                let (mut bold, mut italic) = (cue.style.text.bold, cue.style.text.italic);
                if ui.checkbox(&mut bold, tr("cap-bold")).changed() {
                    change(app, cue.id, false, |c| c.style.text.bold = bold);
                }
                if ui.checkbox(&mut italic, tr("cap-italic")).changed() {
                    change(app, cue.id, false, |c| c.style.text.italic = italic);
                }
            });
            let mut align = cue.style.text.align;
            ComboBox::from_id_salt("caption_alignment")
                .selected_text(tr(align_label(align)))
                .show_choices(ui, |ui| {
                    for value in [
                        ct_model::annotation::HAlign::Left,
                        ct_model::annotation::HAlign::Center,
                        ct_model::annotation::HAlign::Right,
                    ] {
                        ui.selectable_value(&mut align, value, tr(align_label(value)));
                    }
                });
            if align != cue.style.text.align {
                change(app, cue.id, false, |c| c.style.text.align = align);
            }
            ui.horizontal(|ui| {
                ui.label(tr("cap-color"));
                let mut color = cue.style.text.color;
                let response = ui.color_edit_button_srgba_unmultiplied(&mut color);
                accessible_name(&response, &tr("cap-color"));
                if response.changed() {
                    change(app, cue.id, true, |c| c.style.text.color = color);
                }
                let mut enabled = cue.style.background.is_some();
                if ui.checkbox(&mut enabled, tr("cap-background")).changed() {
                    change(app, cue.id, false, |c| {
                        c.style.background = enabled.then_some([0, 0, 0, 180])
                    });
                }
                if let Some(mut color) = cue.style.background {
                    let response = ui.color_edit_button_srgba_unmultiplied(&mut color);
                    accessible_name(&response, &tr("cap-background"));
                    if response.changed() {
                        change(app, cue.id, true, |c| c.style.background = Some(color));
                    }
                }
            });
            let delete = commands::Command::Delete;
            if ui
                .add_enabled(
                    delete.enabled_for(app, cue.id),
                    egui::Button::new(delete.label()),
                )
                .clicked()
            {
                delete.execute_for(app, cue.id);
            }
        });
}

fn align_label(align: ct_model::annotation::HAlign) -> &'static str {
    match align {
        ct_model::annotation::HAlign::Left => "cap-align-left",
        ct_model::annotation::HAlign::Center => "cap-align-center",
        ct_model::annotation::HAlign::Right => "cap-align-right",
    }
}

#[cfg(test)]
mod tests;
