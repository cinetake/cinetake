//! Filtered metadata-only segment browsing; never seek, audio or a model edit.
use super::*;
use crate::scoped_editor::EditorOwner;
use ct_model::ClipId;

#[derive(Default)]
pub(super) struct State {
    reveal: Option<Reveal>,
}
impl State {
    pub(super) fn clear(&mut self) {
        self.reveal = None;
    }
}
struct Reveal {
    document: u64,
    owner: EditorOwner,
    epoch: u64,
    revision: u64,
    focus: Vec<ClipId>,
    selection: Vec<ClipId>,
    record: SourceTranscript,
    segment: TranscriptSegmentId,
    search: String,
}

/// The existing panel predicate, shared by list rendering and both commands.
pub(super) fn filtered(record: &SourceTranscript, search: &str) -> Vec<usize> {
    let query = search.to_lowercase();
    record
        .analysis
        .segments
        .iter()
        .enumerate()
        .filter(|(_, segment)| {
            query.is_empty()
                || segment.reviewed_text.to_lowercase().contains(&query)
                || segment.original_text.to_lowercase().contains(&query)
        })
        .map(|(index, _)| index)
        .collect()
}
fn record(app: &EditorApp) -> Option<&SourceTranscript> {
    let view = &app.transcription_review.transcripts;
    if !view.open
        || view.owner.as_ref() != Some(&(app.doc.instance_id(), app.doc.editor.owner()))
        || removal::pending(app).is_some()
    {
        return None;
    }
    let record = app.root_project().transcripts.get(&view.record?)?;
    (view.displayed.as_ref() == Some(record)).then_some(record)
}
/// Also usable by a captured consent request, where that question is expected.
pub(super) fn context_current(app: &EditorApp) -> bool {
    record(app).is_some()
}
pub fn target(app: &EditorApp, next: bool) -> Option<TranscriptSegmentId> {
    if draft_switch::is_pending(app) {
        return None;
    }
    let record = record(app)?;
    let view = &app.transcription_review.transcripts;
    let selected = view.segment?;
    let visible = filtered(record, &view.search);
    let at = visible
        .iter()
        .position(|&index| record.segment_ids.get(index) == Some(&selected))?;
    let wanted = if next {
        at.checked_add(1)?
    } else {
        at.checked_sub(1)?
    };
    record.segment_ids.get(*visible.get(wanted)?).copied()
}
pub fn step(app: &mut EditorApp, next: bool) -> bool {
    let Some(id) = target(app, next) else {
        return false;
    };
    draft_switch::request_segment_reveal(app, id)
}
pub(super) fn reveal(app: &mut EditorApp, segment: TranscriptSegmentId) {
    let Some(record) = record(app) else {
        return;
    };
    let view = &app.transcription_review.transcripts;
    if view.segment != Some(segment) {
        return;
    }
    let reveal = Reveal {
        document: app.doc.instance_id(),
        owner: app.doc.editor.owner(),
        epoch: app.doc.editor.identity_epoch(),
        revision: app.doc.editor.revision(),
        focus: app.doc.editor.path().to_vec(),
        selection: app.state.selection.clone(),
        record: record.clone(),
        segment,
        search: view.search.clone(),
    };
    app.transcription_review
        .transcripts
        .segment_navigation
        .reveal = Some(reveal);
}
/// Consume exactly once, even if stale. Later manual scroll is never overridden.
pub(super) fn take_reveal(app: &mut EditorApp, visible: &[usize]) -> Option<usize> {
    let reveal = app
        .transcription_review
        .transcripts
        .segment_navigation
        .reveal
        .take()?;
    let view = &app.transcription_review.transcripts;
    let record = record(app)?;
    if reveal.document != app.doc.instance_id()
        || reveal.owner != app.doc.editor.owner()
        || reveal.epoch != app.doc.editor.identity_epoch()
        || reveal.revision != app.doc.editor.revision()
        || reveal.focus != app.doc.editor.path()
        || reveal.selection != app.state.selection
        || record != &reveal.record
        || view.segment != Some(reveal.segment)
        || view.search != reveal.search
    {
        return None;
    }
    visible
        .iter()
        .position(|&index| record.segment_ids.get(index) == Some(&reveal.segment))
}

#[cfg(test)]
mod tests;
