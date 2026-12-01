use super::*;
use ct_engine::silence_analysis::Source;
use ct_model::{ClipId, ClipSource, MediaId};

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Stamp {
    owner: crate::scoped_editor::EditorOwner,
    document: u64,
    epoch: u64,
    scope: Vec<ClipId>,
    revision: u64,
    clip: ClipId,
    media: MediaId,
    source: Source,
    generation: u64,
    settings: Settings,
}

pub(super) fn current(app: &EditorApp) -> Option<Stamp> {
    let [id] = app.state.selection.as_slice() else {
        return None;
    };
    let clip = app.project().timeline.clip(*id)?;
    if clip.is_still() || app.is_dragging_edit() {
        return None;
    }
    let ClipSource::Media {
        media,
        audio_stream: Some(stream),
        ..
    } = clip.source
    else {
        return None;
    };
    let item = app.project().media(media)?;
    let audio = item.info.audio.iter().find(|audio| audio.index == stream)?;
    if !(1..=2).contains(&audio.channels) {
        return None;
    }
    let entry = app.media.get(media)?;
    if entry.status != crate::media_library::EntryStatus::Ready || entry.path != item.path {
        return None;
    }
    Some(Stamp {
        owner: app.doc.editor.owner(),
        document: app.doc.instance_id(),
        epoch: app.doc.editor.identity_epoch(),
        scope: app.doc.editor.path().to_vec(),
        revision: app.doc.editor.revision(),
        clip: *id,
        media,
        source: Source {
            path: item.path.clone(),
            stream_index: Some(stream),
        },
        generation: entry.generation(),
        settings: app.silence_review.settings,
    })
}

impl Stamp {
    pub(super) fn request(&self) -> Request {
        self.settings.request(self.source.clone())
    }
    pub(super) fn clip(&self, app: &EditorApp) -> Option<Clip> {
        app.project().timeline.clip(self.clip).cloned()
    }
}
