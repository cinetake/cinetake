//! Explicit UI navigation consent, separate from persisted reviewed corrections.
use super::*;
use crate::scoped_editor::EditorOwner;
use crate::ui::direction::ShowMirrored as _;
use ct_model::ClipId;
use egui::{Id, Modal, PointerButton};

#[derive(Default)]
pub(super) struct State {
    pending: Option<Arc<Request>>,
    // One bounded press token; never a map of old editor/record/widget IDs.
    pressed: Option<Arc<Request>>,
}
impl State {
    pub(super) fn clear(&mut self) {
        self.pending = None;
        self.pressed = None;
    }
}

#[derive(Clone, Copy)]
enum Target {
    Record(TranscriptId),
    Segment(TranscriptSegmentId),
}
impl Target {
    fn same(self, app: &EditorApp) -> bool {
        let view = &app.transcription_review.transcripts;
        match self {
            Self::Record(id) => view.record == Some(id),
            Self::Segment(id) => view.segment == Some(id),
        }
    }
    fn resolve(self, app: &EditorApp) -> Option<&SourceTranscript> {
        let record = match self {
            Self::Record(id) => app.root_project().transcripts.get(&id)?,
            Self::Segment(id) => {
                let current = app.transcription_review.transcripts.record?;
                let record = app.root_project().transcripts.get(&current)?;
                record.segment(&id)?;
                record
            }
        };
        record.validate().ok()?;
        Some(record)
    }
    fn select(self, app: &mut EditorApp, reveal: bool) {
        match self {
            Self::Record(id) => select_record(app, id),
            Self::Segment(id) => select_segment(app, id),
        }
        if reveal && let Self::Segment(id) = self {
            segment_navigation::reveal(app, id);
        }
    }
}

pub(super) struct Request {
    document: u64,
    owner: EditorOwner,
    epoch: u64,
    revision: u64,
    focus: Vec<ClipId>,
    selection: Vec<ClipId>,
    record: SourceTranscript,
    segment: TranscriptSegmentId,
    text: String,
    target: Target,
    target_record: SourceTranscript,
    filter: Option<String>,
}
impl Request {
    fn capture(app: &EditorApp, target: Target, reveal: bool) -> Option<Self> {
        let view = &app.transcription_review.transcripts;
        let id = view.record?;
        let record = app.root_project().transcripts.get(&id)?;
        let segment = view.segment?;
        record.segment(&segment)?;
        if !view.open
            || view.owner.as_ref() != Some(&(app.doc.instance_id(), app.doc.editor.owner()))
            || view.displayed.as_ref() != Some(record)
        {
            return None;
        }
        Some(Self {
            document: app.doc.instance_id(),
            owner: app.doc.editor.owner(),
            epoch: app.doc.editor.identity_epoch(),
            revision: app.doc.editor.revision(),
            focus: app.doc.editor.path().to_vec(),
            selection: app.state.selection.clone(),
            record: record.clone(),
            segment,
            text: view.text.clone(),
            target,
            target_record: target.resolve(app)?.clone(),
            filter: reveal.then(|| view.search.clone()),
        })
    }
    fn current(&self, app: &EditorApp) -> bool {
        let view = &app.transcription_review.transcripts;
        view.open
            && self.document == app.doc.instance_id()
            && self.owner == app.doc.editor.owner()
            && self.epoch == app.doc.editor.identity_epoch()
            && self.revision == app.doc.editor.revision()
            && self.focus == app.doc.editor.path()
            && self.selection == app.state.selection
            && view.owner.as_ref() == Some(&(self.document, self.owner.clone()))
            && view.record == Some(self.record.id)
            && view.segment == Some(self.segment)
            && view.text == self.text
            && view.displayed.as_ref() == Some(&self.record)
            && app.root_project().transcripts.get(&self.record.id) == Some(&self.record)
            && self.target.resolve(app) == Some(&self.target_record)
            && self.filter.as_ref().is_none_or(|filter| {
                &view.search == filter && segment_navigation::context_current(app)
            })
    }
}

pub(super) fn is_pending(app: &EditorApp) -> bool {
    app.transcription_review
        .transcripts
        .draft_switch
        .pending
        .is_some()
}
fn pending(app: &EditorApp) -> Option<Arc<Request>> {
    app.transcription_review
        .transcripts
        .draft_switch
        .pending
        .clone()
}
fn dirty(app: &EditorApp) -> bool {
    let view = &app.transcription_review.transcripts;
    view.record
        .and_then(|id| app.root_project().transcripts.get(&id))
        .and_then(|record| record.segment(&view.segment?))
        .is_some_and(|segment| view.text != segment.reviewed_text)
}
fn request(app: &mut EditorApp, target: Target, reveal: bool) -> bool {
    // Preserve same-target no-ops, even with a draft or a pending question.
    if target.same(app) || is_pending(app) || target.resolve(app).is_none() {
        return false;
    }
    if !dirty(app) {
        target.select(app, reveal);
        return true;
    }
    let Some(request) = Request::capture(app, target, reveal) else {
        return false;
    };
    app.transcription_review
        .transcripts
        .segment_navigation
        .clear();
    app.transcription_review.transcripts.draft_switch.pending = Some(Arc::new(request));
    true
}
pub(super) fn request_record(app: &mut EditorApp, id: TranscriptId) -> bool {
    request(app, Target::Record(id), false)
}
pub(super) fn request_segment(app: &mut EditorApp, id: TranscriptSegmentId) -> bool {
    request(app, Target::Segment(id), false)
}
pub(super) fn request_segment_reveal(app: &mut EditorApp, id: TranscriptSegmentId) -> bool {
    request(app, Target::Segment(id), true)
}
fn cancel(app: &mut EditorApp) {
    app.transcription_review.transcripts.draft_switch.clear();
    app.transcription_review
        .transcripts
        .segment_navigation
        .clear();
}
fn discard(app: &mut EditorApp, request: &Arc<Request>) -> bool {
    // An old rendered/pressed button cannot act on a replacement question.
    if !pending(app).is_some_and(|current| Arc::ptr_eq(&current, request)) {
        return false;
    }
    let current = request.current(app);
    cancel(app);
    if !current {
        return false;
    }
    request.target.select(app, request.filter.is_some());
    true
}
pub(super) fn update(app: &mut EditorApp) {
    if pending(app).is_some_and(|request| !request.current(app)) {
        cancel(app);
    }
}

pub(super) fn show(app: &mut EditorApp, ctx: &Context) {
    update(app);
    let Some(request) = pending(app) else {
        return;
    };
    let mut keep = false;
    let mut discard_request = None;
    let modal = Modal::new(Id::new("transcript-dirty-draft-switch")).show_mirrored(ctx, |ui| {
        ui.set_max_width(460.0);
        ui.heading(ct_i18n::tr("transcript-draft-switch-title"));
        ui.label(ct_i18n::tr("transcript-draft-switch-note"));
        ui.horizontal_wrapped(|ui| {
            keep = ui
                .button(ct_i18n::tr("transcript-draft-switch-keep"))
                .clicked();
            let response = ui.button(ct_i18n::tr("transcript-draft-switch-discard"));
            if response.hovered()
                && ui.input(|input| input.pointer.button_pressed(PointerButton::Primary))
            {
                app.transcription_review.transcripts.draft_switch.pressed = Some(request.clone());
            }
            if response.clicked() {
                // Keyboard/UIA starts a fresh action; pointer release requires its
                // actual press token, never fresh authority from a new owner.
                discard_request =
                    if ui.input(|input| input.pointer.button_released(PointerButton::Primary)) {
                        app.transcription_review
                            .transcripts
                            .draft_switch
                            .pressed
                            .take()
                    } else {
                        Some(request.clone())
                    };
            }
        });
    });
    if !ctx.input(|input| input.pointer.any_down()) {
        app.transcription_review.transcripts.draft_switch.pressed = None;
    }
    if keep || (modal.should_close() && discard_request.is_none()) {
        cancel(app);
    } else if let Some(request) = discard_request
        && !discard(app, &request)
    {
        app.notify(ct_i18n::tr("transcript-draft-switch-stale"), true);
    }
}

#[cfg(test)]
mod tests;
