//! Runtime authority is independent from reusable serialized IDs and revisions.
use super::*;
use crate::media_library::EntryStatus;
use crate::scoped_editor::EditorOwner;
use ct_model::{Clip, ClipId, ClipSource, MediaItem};

#[derive(Clone)]
pub(super) struct Stamp {
    document: u64,
    editor: EditorOwner,
    epoch: u64,
    revision: u64,
    path: Vec<ClipId>,
    selection: Vec<ClipId>,
    pub record: SourceTranscript,
    pub media: MediaItem,
    generation: u64,
}

impl Stamp {
    pub fn capture(app: &EditorApp, id: TranscriptId) -> Option<Self> {
        let record = app.root_project().transcripts.get(&id)?.clone();
        let media = app.root_project().media(record.media)?.clone();
        if media
            .info
            .audio
            .iter()
            .find(|s| s.index == record.stream.index)
            != Some(&record.stream)
        {
            return None;
        }
        let entry = app.media.get(media.id)?;
        if entry.status != EntryStatus::Ready
            || entry.path != media.path
            || entry.info.as_ref() != Some(&media.info)
        {
            return None;
        }
        Some(Self {
            document: app.doc.instance_id(),
            editor: app.doc.editor.owner(),
            epoch: app.doc.editor.identity_epoch(),
            revision: app.doc.editor.revision(),
            path: app.doc.editor.path().to_vec(),
            selection: app.state.selection.clone(),
            record,
            media,
            generation: entry.generation(),
        })
    }
    pub fn current(&self, app: &EditorApp) -> bool {
        app.transcription_review.transcripts.open
            && app.transcription_review.transcripts.record == Some(self.record.id)
            && self.document == app.doc.instance_id()
            && self.editor == app.doc.editor.owner()
            && self.epoch == app.doc.editor.identity_epoch()
            && self.revision == app.doc.editor.revision()
            && self.path == app.doc.editor.path()
            && self.selection == app.state.selection
            && app.root_project().transcripts.get(&self.record.id) == Some(&self.record)
            && app.root_project().media(self.media.id) == Some(&self.media)
            && app.media.get(self.media.id).is_some_and(|entry| {
                entry.generation() == self.generation
                    && entry.status == EntryStatus::Ready
                    && entry.path == self.media.path
                    && entry.info.as_ref() == Some(&self.media.info)
            })
    }
}

pub(super) fn idle(app: &EditorApp) -> bool {
    !app.is_dragging_edit()
        && !app.is_recorder_open()
        && !app.is_placing_narration()
        && !app.is_placing_recording()
        && app.state.pending.is_none()
        && app.is_enabled(crate::actions::Action::AddMarker)
        && !app.transcription_review.is_busy()
}

pub(super) fn occurrence<'a>(app: &'a EditorApp, record: &SourceTranscript) -> Option<&'a Clip> {
    if !idle(app) || app.preview.is_some() || app.is_focused_scope_locked() {
        return None;
    }
    let [id] = app.state.selection.as_slice() else {
        return None;
    };
    let at = app.project().timeline.find(*id)?;
    let track = &app.project().timeline.tracks[at.track];
    let clip = &track.clips[at.index];
    if track.locked || clip.is_still() {
        return None;
    }
    match clip.source {
        ClipSource::Media {
            media,
            audio_stream: Some(stream),
            ..
        } if media == record.media && stream == record.stream.index => Some(clip),
        _ => None,
    }
}

/// First timeline tick whose floor-scaled source clock reaches the source range.
/// All products/endpoints use i128, and a segment outside this occurrence's trim
/// cannot navigate another occurrence or clamp to an unrelated boundary.
pub(super) fn seek_time(clip: &Clip, source: std::ops::Range<Time>) -> Option<Time> {
    let speed = i128::from(clip.speed.ppm());
    if speed <= 0 || clip.duration <= Time::ZERO {
        return None;
    }
    let origin = i128::from(clip.source_in.ticks());
    let length = i128::from(clip.duration.ticks());
    let source_end = origin.checked_add(length.checked_mul(speed)?.div_euclid(1_000_000))?;
    let from = i128::from(source.start.ticks()).max(origin);
    let end = i128::from(source.end.ticks()).min(source_end);
    if from >= end {
        return None;
    }
    let numerator = (from - origin).checked_mul(1_000_000)?;
    let offset = numerator.div_euclid(speed) + i128::from(numerator.rem_euclid(speed) != 0);
    if offset < 0 || offset >= length {
        return None;
    }
    let actual = origin.checked_add(offset.checked_mul(speed)?.div_euclid(1_000_000))?;
    if actual >= end {
        return None;
    }
    i64::try_from(i128::from(clip.start.ticks()).checked_add(offset)?)
        .ok()
        .map(Time)
}
