//! Explicit append from saved corrected source segments; no recognition or inferred word ends.
use super::*;
use ct_model::{Clip, ClipSource, Project};
use std::sync::atomic::AtomicBool;

mod panel;
mod preview;
pub(crate) use panel::show_window;

const MAX_ROWS: usize = 64;
const MAX_ROW_BYTES: usize = 4096;
const MAX_DRAFT_BYTES: usize = 65_536;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub start: Time,
    pub end: Time,
    pub text: String,
    pub included: bool,
    pub clipped_to_trim: bool,
}

#[derive(Clone, PartialEq, Eq)]
struct Selection {
    segment: TranscriptSegmentId,
    marks: (Option<TranscriptSegmentId>, Option<TranscriptSegmentId>),
    ids: Vec<TranscriptSegmentId>,
}

#[derive(Clone)]
struct Capture {
    stamp: authority::Stamp,
    pin: Arc<verification::SourcePin>,
    project: Arc<Project>,
    clip: Clip,
    selection: Selection,
}
impl Capture {
    fn current(&self, app: &EditorApp) -> bool {
        allowed(app)
            && self.stamp.current(app)
            && app.root_project() == self.project.as_ref()
            && authority::occurrence(app, &self.stamp.record) == Some(&self.clip)
            && selected(app, &self.stamp.record).as_ref() == Ok(&self.selection)
            && app
                .transcription_review
                .transcripts
                .verified
                .as_ref()
                .is_some_and(|(_, pin)| Arc::ptr_eq(pin, &self.pin))
    }
    fn source_current(&self) -> bool {
        self.pin.fingerprint() == &self.stamp.record.analysis.fingerprint
            && self
                .pin
                .verify(&self.stamp.media.path, &AtomicBool::new(false))
                .is_ok()
    }
}

#[derive(Default)]
pub(crate) struct State {
    capture: Option<Capture>,
    rows: Vec<Row>,
    preview: preview::Session,
    error: Option<&'static str>,
}
impl State {
    pub(super) fn revoke(&mut self) {
        self.capture = None;
        self.rows.clear();
        self.preview.stop();
        self.error = None;
    }
}
fn state(app: &EditorApp) -> &State {
    &app.transcription_review.transcripts.caption_append
}
fn state_mut(app: &mut EditorApp) -> &mut State {
    &mut app.transcription_review.transcripts.caption_append
}
fn allowed(app: &EditorApp) -> bool {
    let view = &app.transcription_review.transcripts;
    view.open
        && app.doc.editor.path().is_empty()
        && !app.has_open_live_edit()
        && authority::idle(app)
        && !draft_switch::is_pending(app)
        && removal::pending(app).is_none()
        && !reviewed_cut::is_open(app)
        && !reviewed_cut::owns_audition(app)
        && !span_review::owns_audition(app)
        && !app.alignment_review.owns_audition()
        && !app.timed_layout_review.is_open()
        && !app.training_review.is_open()
        && app.preview.is_none()
}
fn selected(app: &EditorApp, record: &SourceTranscript) -> Result<Selection, &'static str> {
    let view = &app.transcription_review.transcripts;
    let segment = view.segment.ok_or("transcript-caption-append-stale")?;
    let saved = record
        .segment(&segment)
        .ok_or("transcript-caption-append-stale")?;
    if view.text != saved.reviewed_text {
        return Err("transcript-caption-append-stale");
    }
    let marks = span_review::markers(app);
    let ids = match marks {
        (None, None) if !span_review::has_marks(app) => vec![segment],
        (Some(first), Some(last)) => {
            let first = record
                .segment_ids
                .iter()
                .position(|id| *id == first)
                .ok_or("transcript-caption-append-invalid-range")?;
            let last = record
                .segment_ids
                .iter()
                .position(|id| *id == last)
                .ok_or("transcript-caption-append-invalid-range")?;
            if first > last {
                return Err("transcript-caption-append-invalid-range");
            }
            if last - first >= MAX_ROWS {
                return Err("transcript-caption-append-limit");
            }
            record.segment_ids[first..=last].to_vec()
        }
        _ => return Err("transcript-caption-append-invalid-range"),
    };
    Ok(Selection {
        segment,
        marks,
        ids,
    })
}

fn binding_current(stamp: &authority::Stamp, clip: &Clip) -> bool {
    let ClipSource::Media {
        media,
        video_stream,
        audio_stream: Some(audio),
    } = clip.source
    else {
        return false;
    };
    media == stamp.record.media
        && audio == stamp.record.stream.index
        && !stamp.media.info.is_still_image
        && stamp
            .media
            .info
            .audio
            .iter()
            .filter(|stream| stream.index == audio)
            .count()
            == 1
        && !stamp
            .media
            .info
            .video
            .iter()
            .any(|stream| stream.index == audio)
        && video_stream.is_none_or(|video| {
            stamp
                .media
                .info
                .video
                .iter()
                .filter(|stream| stream.index == video)
                .count()
                == 1
                && !stamp
                    .media
                    .info
                    .audio
                    .iter()
                    .any(|stream| stream.index == video)
        })
}

fn text_budget<'a>(texts: impl Iterator<Item = &'a str>) -> Result<(), &'static str> {
    let mut total = 0usize;
    for text in texts {
        if text.len() > MAX_ROW_BYTES {
            return Err("transcript-caption-append-invalid-text");
        }
        total = total
            .checked_add(text.len())
            .ok_or("transcript-caption-append-limit")?;
        if total > MAX_DRAFT_BYTES {
            return Err("transcript-caption-append-limit");
        }
    }
    Ok(())
}
fn interval(start: Time, end: Time) -> bool {
    start >= Time::ZERO
        && i128::from(end.ticks()) - i128::from(start.ticks())
            >= i128::from(Time::from_millis(1).ticks())
}
fn map_rows(
    record: &SourceTranscript,
    clip: &Clip,
    selected: &Selection,
) -> Result<Vec<Row>, &'static str> {
    if selected.ids.is_empty() || selected.ids.len() > MAX_ROWS {
        return Err("transcript-caption-append-limit");
    }
    text_budget(
        selected
            .ids
            .iter()
            .map(|id| {
                record
                    .segment(id)
                    .map(|segment| segment.reviewed_text.as_str())
                    .ok_or("transcript-caption-append-stale")
            })
            .collect::<Result<Vec<_>, _>>()?
            .into_iter(),
    )?;
    selected
        .ids
        .iter()
        .map(|id| {
            let proposal = range::propose(record, *id, *id, clip)
                .map_err(|_| "transcript-caption-append-invalid-range")?;
            if !interval(proposal.timeline.start, proposal.timeline.end) {
                return Err("transcript-caption-append-invalid-range");
            }
            Ok(Row {
                start: proposal.timeline.start,
                end: proposal.timeline.end,
                text: record
                    .segment(id)
                    .ok_or("transcript-caption-append-stale")?
                    .reviewed_text
                    .clone(),
                included: true,
                clipped_to_trim: proposal.clipped_to_trim,
            })
        })
        .collect()
}

/// Pure admission. Complete per-segment clock validation and source-pin metadata
/// checks happen at the explicit Prepare boundary, never by hashing during paint.
pub(crate) fn can_prepare(app: &EditorApp) -> bool {
    if !allowed(app) || state(app).capture.is_some() || state(app).preview.busy() {
        return false;
    }
    let Some((stamp, _, _)) = super::current(app) else {
        return false;
    };
    let Some(clip) = authority::occurrence(app, &stamp.record) else {
        return false;
    };
    let Ok(selection) = selected(app, &stamp.record) else {
        return false;
    };
    binding_current(stamp, clip)
        && text_budget(selection.ids.iter().filter_map(|id| {
            stamp
                .record
                .segment(id)
                .map(|segment| segment.reviewed_text.as_str())
        }))
        .is_ok()
}
pub(crate) fn prepare(app: &mut EditorApp, ctx: &Context) -> bool {
    update(app, ctx);
    if !can_prepare(app) {
        return false;
    }
    let Some((stamp, _, _)) = super::current(app) else {
        return false;
    };
    let clip = authority::occurrence(app, &stamp.record).unwrap().clone();
    let selection = selected(app, &stamp.record).unwrap();
    let capture = Capture {
        stamp: stamp.clone(),
        pin: Arc::clone(
            &app.transcription_review
                .transcripts
                .verified
                .as_ref()
                .unwrap()
                .1,
        ),
        project: Arc::new(app.root_project().clone()),
        clip,
        selection,
    };
    if !capture.source_current() {
        state_mut(app).error = Some("transcript-caption-append-stale");
        return false;
    }
    let rows = match map_rows(&capture.stamp.record, &capture.clip, &capture.selection) {
        Ok(rows) => rows,
        Err(key) => {
            state_mut(app).error = Some(key);
            return false;
        }
    };
    if !capture.current(app) {
        return false;
    }
    let review = state_mut(app);
    review.capture = Some(capture);
    review.rows = rows;
    review.error = None;
    true
}
fn current(app: &EditorApp) -> bool {
    state(app)
        .capture
        .as_ref()
        .is_some_and(|capture| capture.current(app))
}
pub(crate) fn is_open(app: &EditorApp) -> bool {
    state(app).capture.is_some()
}
pub(crate) fn rows(app: &EditorApp) -> Option<&[Row]> {
    current(app).then_some(state(app).rows.as_slice())
}
fn rows_valid(rows: &[Row]) -> Result<(), &'static str> {
    if rows.is_empty() || rows.len() > MAX_ROWS {
        return Err("transcript-caption-append-limit");
    }
    text_budget(rows.iter().map(|row| row.text.as_str()))?;
    if rows.iter().any(|row| !interval(row.start, row.end)) {
        return Err("transcript-caption-append-invalid-range");
    }
    if !rows.iter().any(|row| row.included) {
        return Err("transcript-caption-append-empty");
    }
    if rows
        .iter()
        .any(|row| row.included && row.text.trim().is_empty())
    {
        return Err("transcript-caption-append-invalid-text");
    }
    Ok(())
}
pub(crate) fn can_apply(app: &EditorApp) -> bool {
    current(app) && rows_valid(&state(app).rows).is_ok()
}
pub(crate) fn error(app: &EditorApp) -> Option<&'static str> {
    state(app)
        .error
        .or_else(|| state(app).preview.error())
        .or_else(|| {
            current(app)
                .then(|| rows_valid(&state(app).rows).err())
                .flatten()
        })
}
pub(crate) fn close(app: &mut EditorApp) {
    state_mut(app).revoke();
}
pub(crate) fn set_text(app: &mut EditorApp, index: usize, text: String) -> bool {
    if !current(app)
        || state(app)
            .rows
            .get(index)
            .is_none_or(|row| row.text == text)
    {
        return false;
    }
    let total = state(app).rows.iter().enumerate().map(|(at, row)| {
        if at == index {
            text.as_str()
        } else {
            row.text.as_str()
        }
    });
    if let Err(key) = text_budget(total) {
        state_mut(app).error = Some(key);
        return false;
    }
    let review = state_mut(app);
    review.rows[index].text = text;
    review.preview.stop();
    review.error = None;
    true
}
pub(crate) fn set_included(app: &mut EditorApp, index: usize, included: bool) -> bool {
    if !current(app)
        || state(app)
            .rows
            .get(index)
            .is_none_or(|row| row.included == included)
    {
        return false;
    }
    let review = state_mut(app);
    review.rows[index].included = included;
    review.preview.stop();
    review.error = None;
    true
}

fn append(project: &mut Project, rows: &[Row]) -> Result<(), EditError> {
    rows_valid(rows).map_err(|_| EditError::Nothing)?;
    let original = project.timeline.captions.clone();
    original.validate().map_err(|_| EditError::Nothing)?;
    let mut reserved = original.cues.iter().map(|cue| cue.id).collect();
    for row in rows.iter().filter(|row| row.included) {
        let id = project.timeline.captions.add_with_reserved(
            row.start,
            row.end,
            row.text.clone(),
            &mut reserved,
        );
        let cue = project
            .timeline
            .captions
            .cue(id)
            .ok_or(EditError::Nothing)?;
        if (cue.start, cue.end, cue.text.as_str()) != (row.start, row.end, row.text.as_str()) {
            return Err(EditError::Nothing);
        }
    }
    // Ordinary sorting must not rewrite the existing manual payload. An imported
    // file keeps its own cue order until the first edit, which sorts it once.
    let mut sorted = original.clone();
    sorted.sort();
    let old_ids: std::collections::HashSet<_> = original.cues.iter().map(|cue| cue.id).collect();
    let retained = project
        .timeline
        .captions
        .cues
        .iter()
        .filter(|cue| old_ids.contains(&cue.id));
    if !retained.eq(sorted.cues.iter()) {
        return Err(EditError::Nothing);
    }
    project
        .timeline
        .captions
        .validate()
        .map_err(|_| EditError::Nothing)
}
pub(crate) fn apply(app: &mut EditorApp, ctx: &Context) -> bool {
    update(app, ctx);
    if !can_apply(app) {
        return false;
    }
    if !state(app).capture.as_ref().unwrap().source_current() {
        state_mut(app).revoke();
        state_mut(app).error = Some("transcript-caption-append-stale");
        return false;
    }
    app.finish_live_edit();
    update(app, ctx);
    if !can_apply(app) {
        return false;
    }
    let capture = state(app).capture.as_ref().unwrap().clone();
    let draft = state(app).rows.clone();
    let Ok(mapped) = map_rows(&capture.stamp.record, &capture.clip, &capture.selection) else {
        return false;
    };
    if mapped.len() != draft.len()
        || mapped.iter().zip(&draft).any(|(a, b)| {
            (a.start, a.end, a.clipped_to_trim) != (b.start, b.end, b.clipped_to_trim)
        })
        || !capture.current(app)
        || !capture.source_current()
    {
        state_mut(app).revoke();
        return false;
    }
    let expected = Arc::clone(&capture.project);
    let pin = Arc::clone(&capture.pin);
    let path = capture.stamp.media.path.clone();
    let result = app.doc.editor.apply_root_edit(
        &ct_i18n::tr("transcript-caption-append-apply"),
        move |project| {
            if project != expected.as_ref() || pin.verify(&path, &AtomicBool::new(false)).is_err() {
                return Err(EditError::Nothing);
            }
            append(project, &draft)
        },
    );
    match result {
        Ok(()) => {
            // No cue/source selection or transport position is changed. Existing
            // hooks revoke stale asynchronous owners immediately after commit.
            state_mut(app).revoke();
            // Caption append does not change timeline coordinates. Keep an
            // explicitly displayed span range and relinquish only its restore token.
            app.transcription_review.transcripts.span.forget_preview();
            crate::transcription_review::source_changed(app);
            crate::alignment_review::source_changed(app);
            crate::timed_layout_review::selection_changed(app);
            crate::training_review::selection_changed(app);
            true
        }
        Err(_) => {
            state_mut(app).error = Some("transcript-caption-append-stale");
            false
        }
    }
}

pub(crate) fn can_preview(app: &EditorApp, index: usize) -> bool {
    can_apply(app)
        && !state(app).preview.busy()
        && state(app).rows.get(index).is_some_and(|row| row.included)
        && app.canvas_renderer.is_some()
        && !app.root_project().uses_audio_levels()
}
pub(crate) fn start_preview(app: &mut EditorApp, ctx: &Context, index: usize) -> bool {
    update(app, ctx);
    if !can_preview(app, index) {
        return false;
    }
    let capture = state(app).capture.as_ref().unwrap().clone();
    if !capture.source_current() {
        state_mut(app).revoke();
        return false;
    }
    let mut project = capture.project.as_ref().clone();
    if append(&mut project, &state(app).rows).is_err() {
        state_mut(app).error = Some("transcript-caption-append-preview-unavailable");
        return false;
    }
    let at = state(app).rows[index].start;
    let mut preview = std::mem::take(&mut state_mut(app).preview);
    let started = preview.start(
        Arc::new(project),
        at,
        Arc::clone(&capture.pin),
        ctx,
        app.canvas_renderer.as_ref().unwrap(),
    );
    state_mut(app).preview = preview;
    if !started {
        state_mut(app).error = Some("transcript-caption-append-preview-unavailable");
    }
    started
}
pub(crate) fn stop_preview(app: &mut EditorApp) {
    state_mut(app).preview.stop();
}
pub(crate) fn preview_visible(app: &EditorApp) -> bool {
    current(app) && state(app).preview.visible()
}
pub(crate) fn show_preview(app: &mut EditorApp, ui: &mut egui::Ui) {
    update(app, ui.ctx());
    state_mut(app).preview.show(ui);
}
pub(super) fn update(app: &mut EditorApp, ctx: &Context) {
    if is_open(app) && !current(app) {
        state_mut(app).revoke();
    }
    state_mut(app).preview.poll(ctx);
}

#[cfg(test)]
mod tests;
