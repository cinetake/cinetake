//! An explicit runtime draft; phase-preserved curves change only on Apply.

use crate::app::EditorApp;
use crate::{actions::Action, scoped_editor::EditorOwner};
use ct_model::captions::{CaptionFade, CaptionId};
use ct_model::{ClipId, EditError, Time};

mod panel;
pub use panel::show;

fn available(app: &EditorApp) -> bool {
    !app.is_focused_scope_locked()
        && !app.is_dragging_edit()
        && !app.is_recorder_open()
        && !app.is_placing_narration()
        && !app.is_placing_recording()
        && app.state.pending.is_none()
        && app.is_enabled(Action::AddMarker)
}

#[derive(Debug, Clone, Copy)]
pub enum Edge {
    Entry,
    Exit,
}

#[derive(Debug)]
pub struct Draft {
    pub(super) reveal_entry: bool,
    owner: EditorOwner,
    document: u64,
    epoch: u64,
    revision: u64,
    scope: Vec<ClipId>,
    cue: CaptionId,
    start: Time,
    end: Time,
    accepted: CaptionFade,
    duration: Time,
    entry: Time,
    exit: Time,
    custom: bool,
}

impl Draft {
    fn current(&self, app: &EditorApp) -> bool {
        available(app)
            && self.owner == app.doc.editor.owner()
            && self.document == app.doc.instance_id()
            && self.epoch == app.doc.editor.identity_epoch()
            && self.revision == app.doc.editor.revision()
            && self.scope == app.doc.editor.path()
            && app.state.timeline.captions.selected == Some(self.cue)
            && app.project().timeline.captions.cues.iter().any(|cue| {
                cue.id == self.cue
                    && cue.start == self.start
                    && cue.end == self.end
                    && cue.fade.as_ref() == Some(&self.accepted)
            })
    }
}

/// Finish earlier typing before capturing the draft's accepted cue and history.
pub fn open(app: &mut EditorApp, id: CaptionId) -> bool {
    if app.state.timeline.captions.selected != Some(id) || !available(app) {
        return false;
    }
    let owner = app.doc.editor.owner();
    app.finish_live_edit();
    if owner != app.doc.editor.owner()
        || app.state.timeline.captions.selected != Some(id)
        || !available(app)
    {
        return false;
    }
    let Some(cue) = app
        .project()
        .timeline
        .captions
        .cues
        .iter()
        .find(|cue| cue.id == id)
    else {
        return false;
    };
    let Some(accepted) = cue.fade.as_ref() else {
        return false;
    };
    let Some(duration) = cue
        .end
        .0
        .checked_sub(cue.start.0)
        .filter(|ticks| *ticks > 0)
        .map(Time)
    else {
        return false;
    };
    let recognized = accepted.durations(duration);
    let (entry, exit) = recognized.unwrap_or_else(|| {
        CaptionFade::preset(duration)
            .durations(duration)
            .expect("the default preset has canonical edge durations")
    });
    app.state.caption_fade = Some(Draft {
        reveal_entry: false,
        owner,
        document: app.doc.instance_id(),
        epoch: app.doc.editor.identity_epoch(),
        revision: app.doc.editor.revision(),
        scope: app.doc.editor.path().to_vec(),
        cue: id,
        start: cue.start,
        end: cue.end,
        accepted: accepted.clone(),
        duration,
        entry,
        exit,
        custom: recognized.is_none(),
    });
    true
}

/// Called outside the Captions drawer as well, including hidden tool frames.
pub fn sync(app: &mut EditorApp) {
    // This existing runtime hook also runs outside/after the tool drawer. Keep
    // Typewriter authority retired without adding state to the shared app owner.
    super::typewriter_duration::sync(app);
    if app
        .state
        .caption_fade
        .as_ref()
        .is_some_and(|draft| !draft.current(app))
    {
        cancel(app);
    }
}

pub fn cancel(app: &mut EditorApp) {
    app.state.caption_fade = None;
}

pub fn values(app: &EditorApp) -> Option<(Time, Time)> {
    let draft = app
        .state
        .caption_fade
        .as_ref()
        .filter(|draft| draft.current(app))?;
    Some((draft.entry, draft.exit))
}

/// Only the edited edge is clamped. The other edge retains its exact ticks.
pub fn set_edge(app: &mut EditorApp, edge: Edge, value: Time) -> bool {
    sync(app);
    let Some(draft) = &mut app.state.caption_fade else {
        return false;
    };
    match edge {
        Edge::Entry => draft.entry = value.clamp(Time::ZERO, draft.duration - draft.exit),
        Edge::Exit => draft.exit = value.clamp(Time::ZERO, draft.duration - draft.entry),
    }
    true
}

/// Apply only the fade, with one existing root-history transaction when changed.
pub fn apply(app: &mut EditorApp) -> bool {
    sync(app);
    if app.state.caption_fade.is_none() {
        return false;
    }
    app.finish_live_edit();
    sync(app);
    let Some(draft) = app.state.caption_fade.take() else {
        return false;
    };
    let Some(fade) = CaptionFade::with_durations(draft.duration, draft.entry, draft.exit) else {
        return false;
    };
    if fade == draft.accepted {
        return true;
    }
    app.edit(&ct_i18n::tr("cap-fade-durations-apply"), |project| {
        let cue = project
            .timeline
            .captions
            .cue_mut(draft.cue)
            .ok_or(EditError::NotFound)?;
        cue.fade = Some(fade);
        Ok(())
    })
    .is_some()
}

#[cfg(test)]
mod tests;
