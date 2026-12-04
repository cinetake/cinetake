//! "Go to time": moves the playhead to a typed timecode.

use crate::ui::direction::ShowMirrored as _;
use ct_i18n::tr;
use ct_model::Time;
use egui::text::{CCursor, CCursorRange};
use egui::{Context, Id, Key, Modal, TextEdit};

use crate::app::EditorApp;

#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub text: String,
    /// The last confirmed text did not parse.
    pub invalid: bool,
    focused: bool,
}

pub fn open(app: &mut EditorApp) {
    if app.preview.is_some() {
        return;
    }
    app.finish_live_edit();
    app.state.goto_time = Some(State {
        text: app.state.playhead.timecode(app.frame_rate()),
        invalid: false,
        focused: false,
    });
}

/// The time `text` names in the open timeline, clamped to its end.
pub fn target(app: &EditorApp, text: &str) -> Option<Time> {
    Time::parse_timecode(text, app.frame_rate()).map(|time| time.min(app.timeline_end()))
}

/// Seeks to the dialog's text and closes it, or marks the text invalid.
pub fn confirm(app: &mut EditorApp) {
    let Some(state) = &app.state.goto_time else {
        return;
    };
    match target(app, &state.text) {
        Some(time) => {
            app.state.goto_time = None;
            app.go_to_time(time);
        }
        None => {
            if let Some(state) = &mut app.state.goto_time {
                state.invalid = true;
                // Focus and select the text again for the correction.
                state.focused = false;
            }
        }
    }
}

pub fn show(ctx: &Context, app: &mut EditorApp) {
    let Some(mut state) = app.state.goto_time.take() else {
        return;
    };
    let mut confirmed = false;
    let mut cancelled = false;
    let modal = Modal::new(Id::new("goto_time")).show_mirrored(ctx, |ui| {
        ui.set_width(320.0);
        ui.heading(tr("goto-time-title"));
        ui.label(tr("goto-time-hint"));
        let mut output = TextEdit::singleline(&mut state.text)
            .desired_width(f32::INFINITY)
            .hint_text("0:00;00")
            .show(ui);
        let field = output.response.clone();
        crate::ui::widgets::accessible_name(&field, &tr("goto-time-title"));
        if !state.focused {
            // Typing replaces the prefilled time.
            field.request_focus();
            let all = CCursorRange::two(CCursor::new(0), CCursor::new(state.text.chars().count()));
            output.state.cursor.set_char_range(Some(all));
            output.state.store(ui.ctx(), field.id);
            state.focused = true;
        }
        if field.changed() {
            state.invalid = false;
        }
        if field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
            confirmed = true;
        }
        if state.invalid {
            ui.colored_label(ui.visuals().error_fg_color, tr("goto-time-invalid"));
        }
        ui.add_space(6.0);
        ui.with_layout(crate::ui::direction::trailing(ui), |ui| {
            if ui.button(tr("dialog-cancel")).clicked() {
                cancelled = true;
            }
            if ui.button(tr("goto-time-go")).clicked() {
                confirmed = true;
            }
        });
    });
    if cancelled || modal.should_close() {
        return;
    }
    app.state.goto_time = Some(state);
    if confirmed {
        confirm(app);
    }
}
