//! Session-only word identities. Text selection never supplies either cut time.
use super::*;
use word_selection_panel::{Action, View as PanelView};

#[derive(Default)]
pub(super) struct State {
    first: Option<TranscriptWordId>,
    last: Option<TranscriptWordId>,
    // Original click identity remains the anchor when extension reverses direction.
    anchor: Option<TranscriptWordId>,
    capture: Option<(authority::Stamp, Arc<verification::SourcePin>)>,
}
impl State {
    pub(super) fn revoke(&mut self) {
        self.first = None;
        self.last = None;
        self.anchor = None;
        self.capture = None;
    }
    fn marked(&self) -> bool {
        self.first.is_some() || self.last.is_some()
    }
}
fn state(app: &EditorApp) -> &State {
    &app.transcription_review.transcripts.words
}
fn current(app: &EditorApp) -> bool {
    let Some((stamp, pin)) = &state(app).capture else {
        return false;
    };
    !app.has_open_live_edit()
        && stamp.current(app)
        && authority::occurrence(app, &stamp.record).is_some()
        && app
            .transcription_review
            .transcripts
            .verified
            .as_ref()
            .is_some_and(|(_, verified)| {
                Arc::ptr_eq(pin, verified) && pin.snapshot().matches(&stamp.media.path)
            })
}
pub(super) fn update(app: &mut EditorApp) {
    if state(app).capture.is_some() && !current(app) {
        app.transcription_review.transcripts.words.revoke();
        reviewed_cut::close(app);
    }
}
pub(super) fn selection(app: &EditorApp) -> Option<word_selection::Selection> {
    if !current(app) {
        return None;
    }
    let marks = state(app);
    let record = &marks.capture.as_ref()?.0.record;
    let clip = authority::occurrence(app, record)?;
    visible_selection(record, clip, marks.first?, marks.last?)
}
fn visible_selection(
    record: &SourceTranscript,
    clip: &ct_model::Clip,
    first: TranscriptWordId,
    last: TranscriptWordId,
) -> Option<word_selection::Selection> {
    let value = word_selection::resolve(record, first, last).ok()?;
    // Every selected moment must belong to this occurrence; excluded interior
    // points cannot be legitimized by two visible endpoints. No ends are inferred.
    for id in &value.words {
        word_navigation::point_time(clip, record.word_point(id).ok()?)?;
    }
    Some(value)
}

/// A plain click keeps normal navigation and existing visible marks. Shift
/// extends from the latest plain click or explicit first mark in original ID
/// order. Neither gesture derives either manual cut boundary.
pub(super) fn click_word(app: &mut EditorApp, id: TranscriptWordId, extend: bool) -> bool {
    update(app);
    if app.has_open_live_edit() || !word_navigation::can_seek(app, id) {
        return false;
    }
    let Some((stamp, pin, _)) = super::current(app) else {
        return false;
    };
    if !pin.snapshot().matches(&stamp.media.path) {
        app.transcription_review.transcripts.revoke();
        return false;
    }
    let capture = (
        stamp.clone(),
        Arc::clone(
            &app.transcription_review
                .transcripts
                .verified
                .as_ref()
                .unwrap()
                .1,
        ),
    );
    if !extend {
        if !word_navigation::seek_word(app, id) {
            return false;
        }
        let marks = &mut app.transcription_review.transcripts.words;
        marks.capture = Some(capture);
        marks.anchor = Some(id);
        return true;
    }
    let anchor = state(app)
        .anchor
        .or(state(app).first)
        .or(app.transcription_review.transcripts.word)
        .unwrap_or(id);
    let record = &capture.0.record;
    let position = |word| {
        record
            .word_ids
            .iter()
            .position(|candidate| *candidate == word)
    };
    let Some((anchor_index, end_index)) = position(anchor).zip(position(id)) else {
        return false;
    };
    let (first, last) = if anchor_index <= end_index {
        (anchor, id)
    } else {
        (id, anchor)
    };
    let Some(clip) = authority::occurrence(app, record) else {
        return false;
    };
    if visible_selection(record, clip, first, last).is_none() {
        return false;
    }
    let changed = state(app).first != Some(first) || state(app).last != Some(last);
    if !word_navigation::seek_word(app, id) {
        return false;
    }
    if changed {
        // Keep the existing review and its range/audio ownership on a true no-op.
        reviewed_cut::close(app);
    }
    let marks = &mut app.transcription_review.transcripts.words;
    marks.capture = Some(capture);
    marks.anchor = Some(anchor);
    marks.first = Some(first);
    marks.last = Some(last);
    true
}
pub(super) fn allows_cut(app: &EditorApp) -> bool {
    !state(app).marked() || selection(app).is_some()
}
fn can_mark(app: &EditorApp) -> bool {
    !app.has_open_live_edit()
        && word_navigation::can_seek_selected(app)
        && super::current(app)
            .is_some_and(|(stamp, pin, _)| pin.snapshot().matches(&stamp.media.path))
}
pub(super) fn execute(app: &mut EditorApp, action: Action) -> bool {
    update(app);
    if action == Action::Clear {
        if !state(app).marked() {
            return false;
        }
        app.transcription_review.transcripts.words.revoke();
        reviewed_cut::close(app);
        return true;
    }
    if !can_mark(app) {
        return false;
    }
    let id = app.transcription_review.transcripts.word.unwrap();
    let marks = state(app);
    if match action {
        Action::MarkFirst => marks.first == Some(id),
        Action::MarkLast => marks.last == Some(id),
        Action::Clear => unreachable!(),
    } {
        return false;
    }
    let (stamp, pin) = app
        .transcription_review
        .transcripts
        .verified
        .as_ref()
        .unwrap();
    let capture = (stamp.clone(), Arc::clone(pin));
    // A changed text span revokes the whole old cut, including confirmation and
    // audition. Selecting the same endpoint is a true no-op, even in a cut review.
    reviewed_cut::close(app);
    let marks = &mut app.transcription_review.transcripts.words;
    marks.capture = Some(capture);
    match action {
        Action::MarkFirst => {
            marks.first = Some(id);
            marks.anchor = Some(id);
        }
        Action::MarkLast => {
            marks.last = Some(id);
            marks.anchor = marks.first.or(Some(id));
        }
        Action::Clear => unreachable!(),
    }
    true
}
fn panel_view(app: &EditorApp) -> PanelView {
    let marks = state(app);
    let record = marks.capture.as_ref().map(|(stamp, _)| &stamp.record);
    let label =
        |id: Option<TranscriptWordId>| record.and_then(|r| r.word_text(&id?)).map(str::to_owned);
    let selected = selection(app);
    let enabled = can_mark(app);
    PanelView {
        can_mark_first: enabled,
        can_mark_last: enabled,
        can_clear: marks.marked(),
        first_label: label(marks.first),
        last_label: label(marks.last),
        selected_text: selected
            .as_ref()
            .map(|s| s.spans.iter().map(|s| s.text.clone()).collect())
            .unwrap_or_default(),
        word_count: selected.as_ref().map_or(0, |s| s.words.len()),
        complete: selected.is_some(),
    }
}
pub(super) fn controls(ui: &mut egui::Ui, app: &mut EditorApp) {
    update(app);
    let view = panel_view(app);
    for text in view
        .selected_text
        .iter()
        .chain(view.first_label.iter())
        .chain(view.last_label.iter())
    {
        if app.fonts.needs_cjk_for_text(text) {
            app.fonts
                .ensure_cjk(ui.ctx(), app.settings.effective_language());
        }
    }
    if let Some(action) = word_selection_panel::controls(ui, &view) {
        execute(app, action);
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod shift_tests;
