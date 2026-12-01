//! Explicit draft timing for an existing visual reveal; no implicit curve reset.
use crate::{EditorApp, actions::Action, scoped_editor::EditorOwner};
use ct_model::{
    ClipId, EditError, Time,
    captions::{CaptionId, CaptionTypewriter},
};

mod panel;
pub use panel::show;

#[derive(Debug)]
pub struct Draft {
    owner: EditorOwner,
    document: u64,
    epoch: u64,
    revision: u64,
    path: Vec<ClipId>,
    cue: CaptionId,
    start: Time,
    end: Time,
    accepted: CaptionTypewriter,
    cue_duration: Time,
    duration: Time,
    custom: bool,
    reveal_field: bool,
}

fn editable(app: &EditorApp) -> bool {
    !app.is_focused_scope_locked()
        && !app.is_dragging_edit()
        && !app.is_recorder_open()
        && !app.is_placing_narration()
        && !app.is_placing_recording()
        && app.state.pending.is_none()
        && app.is_enabled(Action::AddMarker)
        && app.state.caption_fade.is_none()
}

fn visible(app: &EditorApp) -> bool {
    app.settings.show_tools && app.state.active_tool == crate::ui::tools::Tool::Captions
}

impl Draft {
    fn capture(app: &EditorApp, id: CaptionId) -> Option<Self> {
        if !editable(app) || app.state.timeline.captions.selected != Some(id) {
            return None;
        }
        let cue = app.project().timeline.captions.cue(id)?;
        let accepted = cue.typewriter.as_ref()?;
        accepted.validate().ok()?;
        let cue_duration = Time(cue.end.ticks().checked_sub(cue.start.ticks())?);
        if cue_duration <= Time::ZERO {
            return None;
        }
        let recognized = accepted.reveal_duration(cue_duration);
        let duration = recognized.unwrap_or_else(|| {
            CaptionTypewriter::preset(cue_duration)
                .reveal_duration(cue_duration)
                .expect("preset is canonical")
        });
        Some(Self {
            owner: app.doc.editor.owner(),
            document: app.doc.instance_id(),
            epoch: app.doc.editor.identity_epoch(),
            revision: app.doc.editor.revision(),
            path: app.doc.editor.path().to_vec(),
            cue: id,
            start: cue.start,
            end: cue.end,
            accepted: accepted.clone(),
            cue_duration,
            duration,
            custom: recognized.is_none(),
            reveal_field: false,
        })
    }
    fn current_source(&self, app: &EditorApp) -> bool {
        editable(app)
            && self.owner == app.doc.editor.owner()
            && self.document == app.doc.instance_id()
            && self.epoch == app.doc.editor.identity_epoch()
            && self.revision == app.doc.editor.revision()
            && self.path == app.doc.editor.path()
            && app.state.timeline.captions.selected == Some(self.cue)
            && app
                .project()
                .timeline
                .captions
                .cue(self.cue)
                .is_some_and(|cue| {
                    cue.start == self.start
                        && cue.end == self.end
                        && cue.typewriter.as_ref() == Some(&self.accepted)
                })
    }
    fn current(&self, app: &EditorApp) -> bool {
        visible(app) && self.current_source(app)
    }
}

pub fn can_open(app: &EditorApp, id: CaptionId) -> bool {
    visible(app)
        && app.state.timeline.captions.typewriter_duration.is_none()
        && Draft::capture(app, id).is_some()
}

pub fn open(app: &mut EditorApp, id: CaptionId) -> bool {
    if !visible(app) || app.state.timeline.captions.typewriter_duration.is_some() {
        return false;
    }
    let Some(draft) = Draft::capture(app, id) else {
        return false;
    };
    app.finish_live_edit();
    if !draft.current(app) {
        return false;
    }
    app.state.timeline.captions.typewriter_duration = Some(draft);
    true
}

/// The command is discoverable outside the drawer, but still needs an editable,
/// selected Typewriter cue. Hidden drafts do not acquire extended authority.
pub fn can_reveal(app: &EditorApp, id: CaptionId) -> bool {
    Draft::capture(app, id).is_some()
}

/// Reveal an existing current draft without resetting it, or open a fresh draft
/// after checking the concrete source on both sides of the earlier typing commit.
pub fn reveal(app: &mut EditorApp, id: CaptionId) -> bool {
    sync(app);
    if let Some(draft) = &mut app.state.timeline.captions.typewriter_duration {
        if draft.cue != id {
            return false;
        }
        draft.reveal_field = true;
        return true;
    }
    let Some(mut draft) = Draft::capture(app, id) else {
        return false;
    };
    app.finish_live_edit();
    if !draft.current_source(app) {
        return false;
    }
    app.state.active_tool = crate::ui::tools::Tool::Captions;
    app.settings.show_tools = true;
    if !draft.current(app) {
        return false;
    }
    draft.reveal_field = true;
    app.state.timeline.captions.typewriter_duration = Some(draft);
    true
}

/// Reused by the existing pre/post-frame caption runtime hook, even when hidden.
pub fn sync(app: &mut EditorApp) {
    if app
        .state
        .timeline
        .captions
        .typewriter_duration
        .as_ref()
        .is_some_and(|draft| !draft.current(app))
    {
        cancel(app);
    }
}
pub fn cancel(app: &mut EditorApp) {
    app.state.timeline.captions.typewriter_duration = None;
}
pub fn value(app: &EditorApp) -> Option<Time> {
    app.state
        .timeline
        .captions
        .typewriter_duration
        .as_ref()
        .filter(|draft| draft.current(app))
        .map(|draft| draft.duration)
}
pub fn set_duration(app: &mut EditorApp, value: Time) -> bool {
    sync(app);
    let Some(draft) = &mut app.state.timeline.captions.typewriter_duration else {
        return false;
    };
    if value < Time::ZERO || value > draft.cue_duration {
        return false;
    }
    draft.duration = value;
    true
}

/// Only the accepted Typewriter field is replaced. A canonical no-op returns
/// before ending any unrelated current typing gesture or touching history.
pub fn apply(app: &mut EditorApp) -> bool {
    sync(app);
    let Some(draft) = app.state.timeline.captions.typewriter_duration.as_ref() else {
        return false;
    };
    let Some(replacement) =
        CaptionTypewriter::with_reveal_duration(draft.cue_duration, draft.duration)
    else {
        return false;
    };
    if !draft.custom && draft.accepted == replacement {
        cancel(app);
        return true;
    }
    app.finish_live_edit();
    sync(app);
    let Some(draft) = app.state.timeline.captions.typewriter_duration.take() else {
        return false;
    };
    if !draft.current(app) {
        return false;
    }
    app.edit(&ct_i18n::tr("cap-typewriter-duration-apply"), |project| {
        let cue = project
            .timeline
            .captions
            .cue_mut(draft.cue)
            .ok_or(EditError::NotFound)?;
        if cue.start != draft.start
            || cue.end != draft.end
            || cue.typewriter.as_ref() != Some(&draft.accepted)
        {
            return Err(EditError::Nothing);
        }
        cue.typewriter = Some(replacement);
        Ok(())
    })
    .is_some()
}

#[cfg(test)]
mod tests;
