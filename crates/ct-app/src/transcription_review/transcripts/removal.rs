//! Explicit metadata-only removal; proposal and stale refusal are inert.
use super::*;
use crate::scoped_editor::EditorOwner;
use ct_model::ClipId;

#[derive(Default)]
pub(crate) struct State {
    transition: Arc<()>,
    pending: Option<Snapshot>,
}
impl State {
    pub(super) fn revoke(&mut self) {
        if self.pending.take().is_some() {
            self.transition = Arc::new(());
        }
    }
}

#[derive(Clone)]
struct Snapshot {
    document: u64,
    editor: EditorOwner,
    epoch: u64,
    revision: u64,
    focus: Vec<ClipId>,
    selection: Vec<ClipId>,
    transition: Arc<()>,
    record: SourceTranscript,
}
impl Snapshot {
    fn capture(app: &EditorApp) -> Option<Self> {
        if !allowed(app) {
            return None;
        }
        let view = &app.transcription_review.transcripts;
        let record = selected_record(app)?.clone();
        Some(Self {
            document: app.doc.instance_id(),
            editor: app.doc.editor.owner(),
            epoch: app.doc.editor.identity_epoch(),
            revision: app.doc.editor.revision(),
            focus: app.doc.editor.path().to_vec(),
            selection: app.state.selection.clone(),
            transition: Arc::clone(&view.removal.transition),
            record,
        })
    }
    fn current(&self, app: &EditorApp) -> bool {
        let view = &app.transcription_review.transcripts;
        allowed(app)
            && view.record == Some(self.record.id)
            && Arc::ptr_eq(&self.transition, &view.removal.transition)
            && self.document == app.doc.instance_id()
            && self.editor == app.doc.editor.owner()
            && self.epoch == app.doc.editor.identity_epoch()
            && self.revision == app.doc.editor.revision()
            && self.focus == app.doc.editor.path()
            && self.selection == app.state.selection
            && app.root_project().transcripts.get(&self.record.id) == Some(&self.record)
    }
}

fn allowed(app: &EditorApp) -> bool {
    app.transcription_review.transcripts.open
        && !app.is_dragging_edit()
        && !app.has_open_live_edit()
        && !app.is_recorder_open()
        && !app.is_placing_narration()
        && !app.is_placing_recording()
        && app.state.pending.is_none()
        && app.preview.is_none()
        && !app.is_focused_scope_locked()
}

pub(crate) fn can_propose(app: &EditorApp) -> bool {
    allowed(app) && pending(app).is_none() && selected_record(app).is_some()
}

fn selected_record(app: &EditorApp) -> Option<&SourceTranscript> {
    let id = app.transcription_review.transcripts.record?;
    let record = app.root_project().transcripts.get(&id)?;
    record.validate().ok()?;
    Some(record)
}

/// Captures project-owned metadata only. No file, source/model verification,
/// gesture finishing, cancellation, playback or document edit occurs here.
pub(crate) fn propose(app: &mut EditorApp) -> bool {
    if pending(app).is_some() {
        return false;
    }
    let Some(snapshot) = Snapshot::capture(app) else {
        return false;
    };
    app.transcription_review.transcripts.removal.pending = Some(snapshot);
    true
}

pub(crate) fn pending(app: &EditorApp) -> Option<&SourceTranscript> {
    app.transcription_review
        .transcripts
        .removal
        .pending
        .as_ref()
        .filter(|snapshot| snapshot.current(app))
        .map(|snapshot| &snapshot.record)
}

pub(crate) fn can_confirm(app: &EditorApp) -> bool {
    pending(app).is_some()
}

pub(crate) fn cancel(app: &mut EditorApp) {
    app.transcription_review.transcripts.removal.pending = None;
}

pub(super) fn update(app: &mut EditorApp) {
    if app
        .transcription_review
        .transcripts
        .removal
        .pending
        .as_ref()
        .is_some_and(|snapshot| !snapshot.current(app))
    {
        cancel(app);
    }
}

pub(crate) fn confirm(app: &mut EditorApp) -> bool {
    if !can_confirm(app) {
        cancel(app);
        return false;
    }
    let snapshot = app
        .transcription_review
        .transcripts
        .removal
        .pending
        .as_ref()
        .unwrap()
        .clone();
    // Open gestures are refused before this call, including unchanged gestures.
    // Still recheck both sides of the shared edit boundary.
    app.finish_live_edit();
    if !snapshot.current(app) {
        cancel(app);
        return false;
    }
    let index = app
        .root_project()
        .transcripts
        .records()
        .iter()
        .position(|record| record.id == snapshot.record.id)
        .unwrap();
    let expected = snapshot.record;
    let removed = app.edit_root(&ct_i18n::tr("transcript-remove"), move |project| {
        if project.transcripts.get(&expected.id) != Some(&expected) {
            return Err(EditError::Nothing);
        }
        project
            .remove_source_transcript(&expected.id, expected.edit_revision)
            .map_err(|_| EditError::Nothing)
    });
    if removed.is_none() {
        cancel(app);
        return false;
    }

    // Only a committed removal invalidates asynchronous authorities. Their
    // existing owners retain unfinished workers until actual retirement.
    app.transcription_review.invalidate(Phase::Stale);
    let next = app
        .root_project()
        .transcripts
        .records()
        .get(index)
        .or_else(|| app.root_project().transcripts.records().first())
        .cloned();
    let view = &mut app.transcription_review.transcripts;
    view.span.forget_preview();
    view.revoke();
    view.record = next.as_ref().map(|record| record.id);
    view.segment = next
        .as_ref()
        .and_then(|record| record.segment_ids.first().copied());
    view.text = next
        .as_ref()
        .and_then(|record| record.analysis.segments.first())
        .map(|segment| segment.reviewed_text.clone())
        .unwrap_or_default();
    view.displayed = next;
    true
}

#[cfg(test)]
mod tests;
