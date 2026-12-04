//! One owned document-leave intent; unapplied text is never a document mutation.
use super::*;
use crate::ui::direction::ShowMirrored as _;
use crate::{app::Pending, scoped_editor::EditorOwner};
use ct_model::ClipId;
use egui::{Id, Modal, PointerButton};

#[derive(Default)]
pub(super) struct State {
    pending: Option<Arc<Request>>,
    pressed: Option<Arc<Request>>,
}
impl State {
    pub(super) fn clear(&mut self) {
        self.pending = None;
        self.pressed = None;
    }
}

enum Stage {
    Request(Pending),
    Perform(Pending),
    Close,
    ResetCorrection,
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
    stage: Stage,
}
impl Request {
    fn source(app: &EditorApp) -> Option<(&SourceTranscript, TranscriptSegmentId)> {
        let view = &app.transcription_review.transcripts;
        let record = app.root_project().transcripts.get(&view.record?)?;
        let segment = view.segment?;
        record.segment(&segment)?;
        if view.owner.as_ref() != Some(&(app.doc.instance_id(), app.doc.editor.owner()))
            || view.displayed.as_ref() != Some(record)
        {
            return None;
        }
        Some((record, segment))
    }
    fn capture(app: &EditorApp, stage: Stage) -> Option<Self> {
        let view = &app.transcription_review.transcripts;
        let (record, segment) = Self::source(app)?;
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
            stage,
        })
    }
    fn current(&self, app: &EditorApp) -> bool {
        let view = &app.transcription_review.transcripts;
        self.document == app.doc.instance_id()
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
            && self.record.segment(&self.segment).is_some()
    }
}

pub(crate) fn has_uncommitted_correction(app: &EditorApp) -> bool {
    let view = &app.transcription_review.transcripts;
    if view.owner.as_ref() != Some(&(app.doc.instance_id(), app.doc.editor.owner())) {
        return false;
    }
    // The exact displayed saved row is the comparison basis even if another edit
    // makes prompt capture stale. Such observed work must hold, never authorize leave.
    view.displayed
        .as_ref()
        .filter(|record| Some(record.id) == view.record)
        .and_then(|record| record.segment(&view.segment?))
        .is_some_and(|segment| view.text != segment.reviewed_text)
}
pub(crate) fn transition_pending(app: &EditorApp) -> bool {
    app.transcription_review
        .transcripts
        .document_leave
        .pending
        .is_some()
}
pub(super) fn pending(app: &EditorApp) -> Option<Arc<Request>> {
    app.transcription_review
        .transcripts
        .document_leave
        .pending
        .clone()
}
pub(super) fn invalidate(app: &mut EditorApp) {
    app.transcription_review.transcripts.document_leave.clear();
}
fn intercept(app: &mut EditorApp, stage: impl FnOnce() -> Stage) -> bool {
    // Never retarget an existing question; row-navigation consent is independent.
    if transition_pending(app) || draft_switch::is_pending(app) {
        return true;
    }
    if !has_uncommitted_correction(app) {
        return false;
    }
    if let Some(request) = Request::capture(app, stage()) {
        app.transcription_review.transcripts.document_leave.pending = Some(Arc::new(request));
    } else {
        app.notify(ct_i18n::tr("transcript-draft-switch-stale"), true);
    }
    true
}
pub(crate) fn intercept_request(app: &mut EditorApp, pending: &Pending) -> bool {
    intercept(app, || Stage::Request(pending.clone()))
}
pub(crate) fn intercept_perform(app: &mut EditorApp, pending: &Pending) -> bool {
    intercept(app, || Stage::Perform(pending.clone()))
}
pub(crate) fn intercept_close(app: &mut EditorApp) -> bool {
    intercept(app, || Stage::Close)
}
/// Whether closing would stop at a transcript question ([`intercept_close`]),
/// without asking it.
pub(crate) fn close_would_ask(app: &EditorApp) -> bool {
    transition_pending(app) || draft_switch::is_pending(app) || has_uncommitted_correction(app)
}

pub(crate) fn can_discard_correction(app: &EditorApp) -> bool {
    app.transcription_review.transcripts.open
        && !transition_pending(app)
        && !draft_switch::is_pending(app)
        && has_uncommitted_correction(app)
        // Borrow the saved/displayed row for per-frame admission; only an actual
        // request clones its complete record/text authority below.
        && Request::source(app).is_some()
}
pub(crate) fn request_discard_correction(app: &mut EditorApp) -> bool {
    if !can_discard_correction(app) {
        return false;
    }
    let Some(request) = Request::capture(app, Stage::ResetCorrection) else {
        return false;
    };
    app.transcription_review.transcripts.document_leave.pending = Some(Arc::new(request));
    true
}

pub(super) fn keep(app: &mut EditorApp, request: &Arc<Request>) -> bool {
    if !pending(app).is_some_and(|current| Arc::ptr_eq(&current, request)) {
        return false;
    }
    invalidate(app);
    true
}
pub(super) fn discard(app: &mut EditorApp, request: &Arc<Request>) -> bool {
    if !pending(app).is_some_and(|current| Arc::ptr_eq(&current, request)) {
        return false;
    }
    if !request.current(app) {
        invalidate(app);
        return false;
    }
    let Some(saved) = app
        .root_project()
        .transcripts
        .get(&request.record.id)
        .and_then(|record| record.segment(&request.segment))
        .map(|segment| segment.reviewed_text.clone())
    else {
        invalidate(app);
        return false;
    };
    // Only this exact still-owned local draft changes. No edit, preview revocation
    // or worker cancellation occurs here; ordinary replay retains its own policy.
    app.transcription_review.transcripts.text = saved;
    invalidate(app);
    match &request.stage {
        Stage::Request(pending) => app.request(pending.clone()),
        Stage::Perform(pending) => app.perform(pending.clone()),
        Stage::Close => app.request(Pending::Quit),
        Stage::ResetCorrection => {}
    }
    true
}
pub(super) fn update(app: &mut EditorApp) {
    if pending(app).is_some_and(|request| !request.current(app)) {
        invalidate(app);
    }
}

pub(super) fn show(app: &mut EditorApp, ctx: &Context) {
    update(app);
    let Some(request) = pending(app) else {
        return;
    };
    let mut editing = false;
    let mut discard_request = None;
    let modal = Modal::new(Id::new("transcript-document-leave")).show_mirrored(ctx, |ui| {
        ui.set_max_width(460.0);
        ui.heading(ct_i18n::tr("transcript-leave-title"));
        ui.label(ct_i18n::tr(match &request.stage {
            Stage::ResetCorrection => "transcript-discard-body",
            _ => "transcript-leave-body",
        }));
        ui.horizontal_wrapped(|ui| {
            editing = ui
                .button(ct_i18n::tr("transcript-draft-switch-keep"))
                .clicked();
            let response = ui.button(ct_i18n::tr("transcript-leave-discard"));
            if response.hovered()
                && ui.input(|input| input.pointer.button_pressed(PointerButton::Primary))
            {
                app.transcription_review.transcripts.document_leave.pressed = Some(request.clone());
            }
            if response.clicked() {
                discard_request =
                    if ui.input(|input| input.pointer.button_released(PointerButton::Primary)) {
                        app.transcription_review
                            .transcripts
                            .document_leave
                            .pressed
                            .take()
                    } else {
                        Some(request.clone())
                    };
            }
        });
    });
    if !ctx.input(|input| input.pointer.any_down()) {
        app.transcription_review.transcripts.document_leave.pressed = None;
    }
    if editing || (modal.should_close() && discard_request.is_none()) {
        keep(app, &request);
    } else if let Some(request) = discard_request
        && !discard(app, &request)
    {
        app.notify(ct_i18n::tr("transcript-draft-switch-stale"), true);
    }
}
