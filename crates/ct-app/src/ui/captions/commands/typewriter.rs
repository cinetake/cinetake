//! Immediate caption entry animation toggles with shared pointer and editor authority.

use crate::{EditorApp, actions::Action, scoped_editor::EditorOwner};
use ct_model::{
    ClipId, EditError, Time,
    captions::{Caption, CaptionId, CaptionSlideIn, CaptionTypewriter},
};

#[derive(Clone, Copy)]
pub(super) enum Style {
    Typewriter,
    SlideIn,
}

impl Style {
    fn present(self, cue: &Caption) -> bool {
        match self {
            Self::Typewriter => cue.typewriter.is_some(),
            Self::SlideIn => cue.slide_in.is_some(),
        }
    }

    fn command(self, enabled: bool) -> super::Command {
        match (self, enabled) {
            (Self::Typewriter, true) => super::Command::EnableTypewriter,
            (Self::Typewriter, false) => super::Command::ClearTypewriter,
            (Self::SlideIn, true) => super::Command::EnableSlideIn,
            (Self::SlideIn, false) => super::Command::ClearSlideIn,
        }
    }

    fn widget(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Typewriter => (
                "caption_typewriter",
                "cap-typewriter",
                "caption_typewriter_pointer_authority",
            ),
            Self::SlideIn => (
                "caption_slide_in",
                "cap-slide-in",
                "caption_slide_in_pointer_authority",
            ),
        }
    }
}

fn available(app: &EditorApp) -> bool {
    !app.is_focused_scope_locked()
        && !app.is_dragging_edit()
        && !app.is_recorder_open()
        && !app.is_placing_narration()
        && !app.is_placing_recording()
        && app.state.pending.is_none()
        && app.is_enabled(Action::AddMarker)
}

pub(super) fn enabled_for(app: &EditorApp, id: CaptionId, enabled: bool, style: Style) -> bool {
    available(app)
        && app.state.timeline.captions.selected == Some(id)
        && app.project().timeline.captions.cue(id).is_some_and(|cue| {
            style.present(cue) != enabled
                && (!enabled
                    || cue
                        .end
                        .ticks()
                        .checked_sub(cue.start.ticks())
                        .is_some_and(|duration| duration > 0))
        })
}

#[derive(Clone)]
struct Request {
    document: u64,
    owner: EditorOwner,
    epoch: u64,
    revision: u64,
    path: Vec<ClipId>,
    cue: Caption,
    style: Style,
    enabled: bool,
}
impl Request {
    #[cfg(test)]
    fn capture(app: &EditorApp, id: CaptionId, enabled: bool) -> Option<Self> {
        Self::capture_for(app, id, enabled, Style::Typewriter)
    }

    fn capture_for(app: &EditorApp, id: CaptionId, enabled: bool, style: Style) -> Option<Self> {
        if !enabled_for(app, id, enabled, style) {
            return None;
        }
        let cue = app.project().timeline.captions.cue(id)?.clone();
        Some(Self {
            document: app.doc.instance_id(),
            owner: app.doc.editor.owner(),
            epoch: app.doc.editor.identity_epoch(),
            revision: app.doc.editor.revision(),
            path: app.doc.editor.path().to_vec(),
            cue,
            style,
            enabled,
        })
    }
    fn current(&self, app: &EditorApp) -> bool {
        available(app)
            && self.document == app.doc.instance_id()
            && self.owner == app.doc.editor.owner()
            && self.epoch == app.doc.editor.identity_epoch()
            && self.revision == app.doc.editor.revision()
            && self.path == app.doc.editor.path()
            && app.state.timeline.captions.selected == Some(self.cue.id)
            && app.project().timeline.captions.cue(self.cue.id) == Some(&self.cue)
    }
    fn apply(self, app: &mut EditorApp, label: &str) -> bool {
        if !self.current(app) {
            return false;
        }
        // Committing prior typing retains its separate Undo. It changes neither
        // the accepted cue nor revision; recheck the concrete owner and scope.
        app.finish_live_edit();
        if !self.current(app) {
            return false;
        }
        let changed = app
            .edit(label, |project| {
                let cue = project
                    .timeline
                    .captions
                    .cue_mut(self.cue.id)
                    .ok_or(EditError::NotFound)?;
                if cue != &self.cue || self.style.present(cue) == self.enabled {
                    return Err(EditError::Nothing);
                }
                let duration = if self.enabled {
                    Time(
                        cue.end
                            .ticks()
                            .checked_sub(cue.start.ticks())
                            .ok_or(EditError::InvalidTime)?,
                    )
                } else {
                    Time::ZERO
                };
                // Every toggle changes only its own channel.
                match self.style {
                    Style::Typewriter => {
                        cue.typewriter = self.enabled.then(|| CaptionTypewriter::preset(duration));
                    }
                    Style::SlideIn => {
                        cue.slide_in = self.enabled.then(|| CaptionSlideIn::preset(duration));
                    }
                }
                Ok(())
            })
            .is_some();
        if changed {
            super::super::fade_durations::sync(app);
        }
        changed
    }
}

pub(super) fn execute(app: &mut EditorApp, id: CaptionId, enabled: bool, label: &str) -> bool {
    execute_for(app, id, enabled, label, Style::Typewriter)
}

pub(super) fn execute_for(
    app: &mut EditorApp,
    id: CaptionId,
    enabled: bool,
    label: &str,
    style: Style,
) -> bool {
    Request::capture_for(app, id, enabled, style).is_some_and(|request| request.apply(app, label))
}

pub(in crate::ui::captions) fn checkbox(
    ui: &mut egui::Ui,
    app: &mut EditorApp,
    cue: &Caption,
) -> bool {
    checkbox_for(ui, app, cue, Style::Typewriter)
}

pub(in crate::ui::captions) fn slide_in_checkbox(
    ui: &mut egui::Ui,
    app: &mut EditorApp,
    cue: &Caption,
) -> bool {
    checkbox_for(ui, app, cue, Style::SlideIn)
}

fn checkbox_for(ui: &mut egui::Ui, app: &mut EditorApp, cue: &Caption, style: Style) -> bool {
    let (widget, label, press_id) = style.widget();
    let before = style.present(cue);
    let mut value = before;
    let fresh = Request::capture_for(app, cue.id, !before, style);
    let response = ui
        .push_id(
            (
                widget,
                app.doc.instance_id(),
                app.doc.editor.identity_epoch(),
                app.doc.editor.path().to_vec(),
                cue.id.0,
            ),
            |ui| {
                ui.add_enabled(
                    fresh.is_some(),
                    egui::Checkbox::new(&mut value, ct_i18n::tr(label)),
                )
            },
        )
        .inner;
    let press = egui::Id::new(press_id);
    let pointer_click = response.clicked_by(egui::PointerButton::Primary);
    if ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary))
        && (response.is_pointer_button_down_on() || pointer_click)
    {
        // Retain only this press-to-release authority. A reused public owner or
        // cue between those events must not inherit a queued pointer action.
        ui.data_mut(|data| data.insert_temp(press, fresh.clone()));
    }
    if response.changed() && value != before {
        let request = if pointer_click {
            ui.data_mut(|data| data.remove_temp::<Option<Request>>(press))
                .flatten()
        } else {
            fresh // Explicit current keyboard/accessibility activation.
        };
        if let Some(request) = request.filter(|request| request.enabled == value) {
            request.apply(app, &style.command(value).label());
        }
    }
    if !ui.input(|i| i.pointer.primary_down()) {
        ui.data_mut(|data| data.remove::<Option<Request>>(press));
    }
    app.project()
        .timeline
        .captions
        .cue(cue.id)
        .is_some_and(|cue| style.present(cue))
}

#[cfg(test)]
mod tests;
