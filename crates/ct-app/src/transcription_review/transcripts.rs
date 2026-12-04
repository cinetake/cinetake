//! Stored source transcripts: session-only authority over persistent plain data.
use super::*;
use ct_model::transcript::{SourceTranscript, TranscriptId, TranscriptSegmentId, TranscriptWordId};
mod authority;
pub(crate) mod caption_append;
pub(super) mod document_leave;
#[path = "transcripts/draft_switch/mod.rs"]
mod draft_switch;
pub(crate) use document_leave::{
    can_discard_correction, close_would_ask, has_uncommitted_correction, intercept_close,
    intercept_perform, intercept_request, request_discard_correction, transition_pending,
};
mod filler_candidates;
mod ids;
mod panel;
pub mod prediction_export;
pub(crate) mod range;
pub(crate) mod removal;
pub(crate) mod reviewed_cut;
mod save;
pub(crate) mod segment_navigation;
pub(crate) mod span_review;
mod verification;
mod word_marks;
pub(crate) mod word_navigation;
mod word_selection;
mod word_selection_panel;
pub use panel::show_window;
pub(super) use save::Confirmation;
pub use save::{can_save, confirm_save, save_reviewed};

#[derive(Default)]
pub struct View {
    open: bool,
    owner: Option<(u64, crate::scoped_editor::EditorOwner)>,
    displayed: Option<SourceTranscript>,
    record: Option<TranscriptId>,
    segment: Option<TranscriptSegmentId>,
    word: Option<TranscriptWordId>,
    words: word_marks::State,
    search: String,
    text: String,
    draft_switch: draft_switch::State,
    document_leave: document_leave::State,
    segment_navigation: segment_navigation::State,
    job: Option<verification::Job>,
    verified: Option<(authority::Stamp, Arc<verification::SourcePin>)>,
    span: span_review::State,
    cut: reviewed_cut::State,
    caption_append: caption_append::State,
    removal: removal::State,
    status: Option<&'static str>,
}
impl View {
    pub(super) fn is_verifying(&self) -> bool {
        self.job.is_some()
    }
    fn revoke(&mut self) {
        self.draft_switch.clear();
        self.segment_navigation.clear();
        self.word = None;
        self.words.revoke();
        self.cut.revoke();
        self.caption_append.revoke();
        self.removal.revoke();
        self.span.revoke();
        if let Some(job) = &self.job {
            job.cancel();
        }
        self.verified = None;
        self.status = Some("transcript-unverified");
    }
}
fn sync_owner(app: &mut EditorApp) {
    let owner = (app.doc.instance_id(), app.doc.editor.owner());
    let view = &mut app.transcription_review.transcripts;
    if view.owner.as_ref() != Some(&owner) {
        view.document_leave.clear();
        view.revoke();
        view.owner = Some(owner);
        view.record = None;
        view.segment = None;
        view.displayed = None;
        view.text.clear();
    }
}
pub fn open(app: &mut EditorApp) {
    sync_owner(app);
    app.transcription_review.transcripts.open = true;
}
pub fn close(app: &mut EditorApp) {
    span_review::clear_preview(app);
    let view = &mut app.transcription_review.transcripts;
    view.open = false;
    view.revoke();
}
pub(super) fn selection_changed(app: &mut EditorApp) {
    document_leave::invalidate(app);
    span_review::clear_preview(app);
    app.transcription_review.transcripts.revoke();
}

pub fn select_record(app: &mut EditorApp, id: TranscriptId) {
    if app.transcription_review.transcripts.record == Some(id) {
        return;
    }
    let Some(record) = app.root_project().transcripts.get(&id) else {
        return;
    };
    let displayed = record.clone();
    let segment = record.segment_ids.first().copied();
    let text = record
        .analysis
        .segments
        .first()
        .map(|s| s.reviewed_text.clone())
        .unwrap_or_default();
    document_leave::invalidate(app);
    span_review::clear_preview(app);
    let view = &mut app.transcription_review.transcripts;
    view.revoke();
    view.record = Some(id);
    view.segment = segment;
    view.text = text;
    view.displayed = Some(displayed);
}
pub fn select_segment(app: &mut EditorApp, id: TranscriptSegmentId) {
    let view = &app.transcription_review.transcripts;
    if view.segment == Some(id) {
        return;
    }
    let Some(segment) = view
        .record
        .and_then(|r| app.root_project().transcripts.get(&r))
        .and_then(|r| r.segment(&id))
    else {
        return;
    };
    let text = segment.reviewed_text.clone();
    document_leave::invalidate(app);
    let view = &mut app.transcription_review.transcripts;
    view.caption_append.revoke();
    view.segment = Some(id);
    view.word = None;
    view.text = text;
}
pub(super) fn update(app: &mut EditorApp, ctx: &Context) {
    document_leave::update(app);
    sync_owner(app);
    draft_switch::update(app);
    let stored = app
        .transcription_review
        .transcripts
        .record
        .and_then(|id| app.root_project().transcripts.get(&id))
        .cloned();
    if stored != app.transcription_review.transcripts.displayed {
        let view = &mut app.transcription_review.transcripts;
        view.revoke();
        view.segment = view
            .segment
            .filter(|id| {
                stored
                    .as_ref()
                    .is_some_and(|record| record.segment(id).is_some())
            })
            .or_else(|| stored.as_ref()?.segment_ids.first().copied());
        view.text = stored
            .as_ref()
            .and_then(|record| record.segment(&view.segment?))
            .map(|s| s.reviewed_text.clone())
            .unwrap_or_default();
        view.displayed = stored;
    }
    let invalid = {
        let view = &app.transcription_review.transcripts;
        !view.open
            || view
                .verified
                .as_ref()
                .is_some_and(|(stamp, _)| !stamp.current(app))
            || view.job.as_ref().is_some_and(|job| !job.stamp.current(app))
    };
    if invalid {
        app.transcription_review.transcripts.revoke();
    }
    let finished = app
        .transcription_review
        .transcripts
        .job
        .as_ref()
        .is_some_and(|job| job.is_finished());
    if finished {
        let mut job = app.transcription_review.transcripts.job.take().unwrap();
        let current = !job.is_cancelled() && job.stamp.current(app);
        let result = job.finish();
        let view = &mut app.transcription_review.transcripts;
        match result {
            Ok(pin) if current => {
                view.verified = Some((job.stamp.clone(), Arc::new(pin)));
                view.status = Some("transcript-verified");
            }
            _ if current => view.status = Some("transcript-unavailable"),
            _ => {}
        }
    }
    word_marks::update(app);
    span_review::update(app, ctx);
    reviewed_cut::update(app, ctx);
    removal::update(app);
    caption_append::update(app, ctx);
    if app.transcription_review.transcripts.job.is_some() {
        ctx.request_repaint_after(Duration::from_millis(50));
    }
}
pub fn can_verify(app: &EditorApp) -> bool {
    let view = &app.transcription_review.transcripts;
    view.open
        && !transition_pending(app)
        && !draft_switch::is_pending(app)
        && view.job.is_none()
        && authority::idle(app)
        && view
            .record
            .and_then(|id| authority::Stamp::capture(app, id))
            .is_some()
}
pub fn verify(app: &mut EditorApp, ctx: &Context) -> bool {
    update(app, ctx);
    if !can_verify(app) {
        return false;
    }
    let id = app.transcription_review.transcripts.record.unwrap();
    let Some(stamp) = authority::Stamp::capture(app, id) else {
        return false;
    };
    let view = &mut app.transcription_review.transcripts;
    view.revoke();
    match verification::Job::spawn(stamp, ctx) {
        Ok(job) => {
            view.job = Some(job);
            view.status = Some("transcript-verifying");
            true
        }
        Err(()) => {
            view.status = Some("transcript-unavailable");
            false
        }
    }
}
pub fn cancel_verification(app: &mut EditorApp) {
    app.transcription_review.transcripts.revoke();
}
fn current(
    app: &EditorApp,
) -> Option<(
    &authority::Stamp,
    &verification::SourcePin,
    TranscriptSegmentId,
)> {
    let view = &app.transcription_review.transcripts;
    let (stamp, pin) = view.verified.as_ref()?;
    let segment = view.segment?;
    if !stamp.current(app)
        || stamp.record.segment(&segment).is_none()
        || authority::occurrence(app, &stamp.record).is_none()
    {
        return None;
    }
    Some((stamp, pin.as_ref(), segment))
}
pub fn can_seek(app: &EditorApp) -> bool {
    let Some((stamp, _, segment)) = current(app) else {
        return false;
    };
    stamp
        .record
        .source_range(&segment)
        .ok()
        .and_then(|range| authority::seek_time(authority::occurrence(app, &stamp.record)?, range))
        .is_some()
}
pub fn seek(app: &mut EditorApp) -> bool {
    let Some((stamp, pin, segment)) = current(app) else {
        return false;
    };
    // Explicit action metadata check, never background hashing on the UI thread.
    if !pin.snapshot().matches(&stamp.media.path) {
        app.transcription_review.transcripts.revoke();
        return false;
    }
    let Ok(range) = stamp.record.source_range(&segment) else {
        return false;
    };
    let Some(time) =
        authority::seek_time(authority::occurrence(app, &stamp.record).unwrap(), range)
    else {
        return false;
    };
    app.player.pause();
    app.state.playhead = time;
    true
}
pub fn can_correct(app: &EditorApp) -> bool {
    !transition_pending(app)
        && !draft_switch::is_pending(app)
        && current(app).is_some_and(|(stamp, _, id)| {
            stamp.record.segment(&id).unwrap().reviewed_text
                != app.transcription_review.transcripts.text
        })
}
pub fn correct(app: &mut EditorApp) -> bool {
    if !can_correct(app) {
        return false;
    }
    let Some((stamp, pin, id)) = current(app) else {
        return false;
    };
    if !pin.snapshot().matches(&stamp.media.path) {
        app.transcription_review.transcripts.revoke();
        return false;
    }
    let stamp = stamp.clone();
    let text = app.transcription_review.transcripts.text.clone();
    app.finish_live_edit();
    let Some((after, pin, after_id)) = current(app) else {
        return false;
    };
    if !stamp.current(app)
        || id != after_id
        || after.record != stamp.record
        || !pin.snapshot().matches(&stamp.media.path)
    {
        return false;
    }
    let expected = stamp.record;
    let result = app.edit_root(&ct_i18n::tr("transcript-correct"), move |project| {
        if project.transcripts.get(&expected.id) != Some(&expected) {
            return Err(EditError::Nothing);
        }
        project
            .transcripts
            .correct_text(&expected.id, &id, expected.edit_revision, text)
            .map_err(|_| EditError::Nothing)
    });
    if result == Some(true) {
        app.transcription_review.transcripts.revoke();
        true
    } else {
        app.transcription_review.transcripts.status = Some("transcript-refused");
        false
    }
}

#[cfg(test)]
mod tests;
