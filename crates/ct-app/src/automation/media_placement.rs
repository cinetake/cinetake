//! One prepared incoming clip; no implicit tracks, packing, sidecars or source I/O.
use super::{
    inputs::{Stamp, same_source},
    protocol::{Code, Failure},
};
use crate::{
    EditorApp,
    media_library::{EntryStatus, MediaEntry},
};
use ct_model::timeline::{DEFAULT_STILL_DURATION, MIN_CLIP_DURATION};
use ct_model::{
    Clip, ClipId, ClipSource, EditError, MediaId, MediaItem, MediaKind, Project, Time, TrackId,
};
use std::collections::HashSet;

fn invalid(message: &str) -> Failure {
    Failure::new(Code::InvalidEdit, message)
}
fn unique_media(project: &Project, id: MediaId) -> ct_model::EditResult<&MediaItem> {
    let mut found = project.media.iter().filter(|item| item.id == id);
    let item = found.next().ok_or(EditError::NotFound)?;
    if found.next().is_some() {
        return Err(EditError::InvalidTime);
    }
    Ok(item)
}
fn ordinary(item: &MediaItem) -> ct_model::EditResult<Time> {
    ordinary_with_audio(item, None)
}
fn ordinary_with_audio(
    item: &MediaItem,
    audio_override: Option<usize>,
) -> ct_model::EditResult<Time> {
    let info = &item.info;
    if item.cursor.is_some() || info.kind().is_none() {
        return Err(EditError::InvalidTime);
    }
    let recording_role = |title: Option<&str>| {
        matches!(
            title,
            Some(
                ct_model::media::stream_title::SCREEN
                    | ct_model::media::stream_title::WEBCAM
                    | ct_model::media::stream_title::MICROPHONE
                    | ct_model::media::stream_title::SYSTEM_AUDIO
                    | ct_model::media::stream_title::NARRATION
            )
        )
    };
    let mut streams = HashSet::new();
    for video in &info.video {
        if !streams.insert(video.index)
            || video.width == 0
            || video.height == 0
            || video
                .frame_rate
                .is_some_and(|rate| rate.num == 0 || rate.den == 0)
            || recording_role(video.title.as_deref())
        {
            return Err(EditError::InvalidTime);
        }
    }
    for audio in &info.audio {
        if !streams.insert(audio.index) || recording_role(audio.title.as_deref()) {
            return Err(EditError::InvalidTime);
        }
    }
    let chosen = if let Some(index) = audio_override {
        // An explicit index is an existing GLOBAL stream, never an ordinal,
        // attachment, fallback, or still-image audio permission. Unsupported
        // nonchosen layouts may exist, but malformed descriptors still refuse.
        if info.kind() == Some(MediaKind::Image)
            || info
                .audio
                .iter()
                .any(|audio| audio.sample_rate == 0 || audio.channels == 0)
        {
            return Err(EditError::InvalidTime);
        }
        Some(
            info.audio
                .iter()
                .find(|audio| audio.index == index)
                .ok_or(EditError::InvalidTime)?,
        )
    } else {
        info.audio.first()
    };
    if chosen.is_some_and(|audio| audio.sample_rate == 0 || !(1..=2).contains(&audio.channels)) {
        return Err(EditError::InvalidTime);
    }
    let duration = if info.kind() == Some(MediaKind::Image) {
        if info.video.len() != 1 || !info.audio.is_empty() {
            return Err(EditError::InvalidTime);
        }
        DEFAULT_STILL_DURATION // the ordinary clip_for_media still profile
    } else {
        if info.duration <= Time::ZERO {
            return Err(EditError::InvalidTime);
        }
        info.duration
    };
    if duration < MIN_CLIP_DURATION {
        return Err(EditError::InvalidTime);
    }
    Ok(duration)
}
fn binding_matches(item: &MediaItem, incoming: &Clip, audio_override: Option<usize>) -> bool {
    matches!(&incoming.source, ClipSource::Media {media,video_stream,audio_stream}
        if *media == item.id
            && *video_stream == item.info.video.first().map(|stream| stream.index)
            && *audio_stream == audio_override.or_else(|| item.info.audio.first().map(|stream| stream.index)))
}
fn destination(
    project: &Project,
    track: TrackId,
    at: Time,
    duration: Time,
) -> ct_model::EditResult<usize> {
    if at < Time::ZERO || duration < MIN_CLIP_DURATION {
        return Err(EditError::InvalidTime);
    }
    let end = i64::try_from(i128::from(at.ticks()) + i128::from(duration.ticks()))
        .map(Time)
        .map_err(|_| EditError::InvalidTime)?;
    let mut found = project
        .timeline
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, row)| row.id == track);
    let (index, row) = found.next().ok_or(EditError::NotFound)?;
    if found.next().is_some() {
        return Err(EditError::InvalidTime);
    }
    if row.locked {
        return Err(EditError::Locked);
    }
    if row.magnetic {
        return Err(EditError::UnsupportedGroup(
            "media placement requires a nonmagnetic track".into(),
        ));
    }
    let mut previous = Time::ZERO;
    let mut ids = HashSet::new();
    for clip in &row.clips {
        let clip_end =
            i64::try_from(i128::from(clip.start.ticks()) + i128::from(clip.duration.ticks()))
                .map(Time)
                .map_err(|_| EditError::InvalidTime)?;
        if clip.start < Time::ZERO
            || clip.duration < MIN_CLIP_DURATION
            || clip.start < previous
            || !ids.insert(clip.id)
        {
            return Err(EditError::InvalidTime);
        }
        if clip.start < end && at < clip_end {
            return Err(EditError::Overlap);
        }
        previous = clip_end;
    }
    Ok(index)
}
fn ready<'a>(app: &'a EditorApp, item: &MediaItem) -> Option<&'a MediaEntry> {
    let mut entries = app
        .media
        .entries()
        .iter()
        .filter(|entry| entry.id == item.id);
    let entry = entries.next()?;
    if entries.next().is_some()
        || entry.status != EntryStatus::Ready
        || entry.path != item.path
        || entry.info.as_ref() != Some(&item.info)
        || entry.cursor_path().is_some()
        || !entry.recording_markers.is_empty()
        || entry.recording_drawings != ct_model::recording_drawing::RecordingDrawings::default()
        || entry.recording_marker_error.is_some()
    {
        return None;
    }
    Some(entry)
}
fn failure(error: EditError) -> Failure {
    Failure::new(
        match error {
            EditError::Locked => Code::Locked,
            EditError::NotFound => Code::NotFound,
            _ => Code::InvalidEdit,
        },
        "approved media cannot be placed at this exact root destination",
    )
}

pub(super) struct PreparedPlacement {
    stamp: Stamp,
    media: MediaItem,
    generation: u64,
    track: TrackId,
    incoming: Clip,
    audio_override: Option<usize>,
}
impl PreparedPlacement {
    pub(super) fn prepare(
        app: &EditorApp,
        item: &MediaItem,
        track: TrackId,
        at: Time,
    ) -> Result<Self, Failure> {
        Self::prepare_choice(app, item, track, at, None)
    }
    pub(super) fn prepare_with_audio(
        app: &EditorApp,
        item: &MediaItem,
        track: TrackId,
        at: Time,
        audio_stream: usize,
    ) -> Result<Self, Failure> {
        Self::prepare_choice(app, item, track, at, Some(audio_stream))
    }
    fn prepare_choice(
        app: &EditorApp,
        item: &MediaItem,
        track: TrackId,
        at: Time,
        audio_override: Option<usize>,
    ) -> Result<Self, Failure> {
        if !app.doc.editor.path().is_empty() {
            return Err(invalid(
                "media placement is available only at the root timeline",
            ));
        }
        let current = unique_media(app.root_project(), item.id).map_err(failure)?;
        if !same_source(current, item) {
            return Err(Failure::new(
                Code::StaleDocument,
                "the imported source changed",
            ));
        }
        let duration = match audio_override {
            None => ordinary(current),
            Some(_) => ordinary_with_audio(current, audio_override),
        }
        .map_err(failure)?;
        destination(app.root_project(), track, at, duration).map_err(failure)?;
        app.root_project()
            .timeline
            .validate()
            .map_err(|_| invalid("the root timeline is not valid for ordinary insertion"))?;
        let entry = ready(app, current)
            .ok_or_else(|| invalid("the imported source is not ready for ordinary placement"))?;
        let mut incoming = EditorApp::clip_for_media(current, at);
        if let Some(index) = audio_override {
            let ClipSource::Media { audio_stream, .. } = &mut incoming.source else {
                return Err(invalid("ordinary incoming source is not media"));
            };
            *audio_stream = Some(index);
        }
        if incoming.start != at || incoming.duration != duration {
            return Err(invalid(
                "ordinary media timing is not exact for this placement",
            ));
        }
        Ok(Self {
            stamp: Stamp::capture(app),
            media: current.clone(),
            generation: entry.generation(),
            track,
            incoming,
            audio_override,
        })
    }
    pub(super) fn current(&self, app: &EditorApp) -> bool {
        self.stamp.matches(app)
            && app.doc.editor.path().is_empty()
            && unique_media(app.root_project(), self.media.id).is_ok_and(|item| {
                same_source(item, &self.media)
                    && ordinary_with_audio(item, self.audio_override)
                        .is_ok_and(|duration| duration == self.incoming.duration)
                    && binding_matches(item, &self.incoming, self.audio_override)
                    && ready(app, item).is_some_and(|entry| entry.generation() == self.generation)
            })
            && destination(
                app.root_project(),
                self.track,
                self.incoming.start,
                self.incoming.duration,
            )
            .is_ok()
            && app.root_project().timeline.validate().is_ok()
    }
    pub(super) fn insert(&self, project: &mut Project) -> ct_model::EditResult<ClipId> {
        let current = unique_media(project, self.media.id)?;
        if !same_source(current, &self.media)
            || ordinary_with_audio(current, self.audio_override)? != self.incoming.duration
            || !binding_matches(current, &self.incoming, self.audio_override)
        {
            return Err(EditError::InvalidTime);
        }
        let index = destination(
            project,
            self.track,
            self.incoming.start,
            self.incoming.duration,
        )?;
        // Ordinary insertion's caption/group hooks inspect the whole timeline;
        // qualify their existing clock helpers before entering that old path.
        project
            .timeline
            .validate()
            .map_err(|_| EditError::InvalidTime)?;
        // The ordinary allocator/insert path remains authoritative. Its current
        // private copy may not normalize or follow any pre-existing content here.
        let mut next = project.timeline.clone();
        let id = next.insert_clip(index, self.incoming.clone())?;
        let mut inserted = self.incoming.clone();
        inserted.id = id;
        let mut expected = project.timeline.tracks.clone();
        expected[index].clips.push(inserted);
        expected[index].clips.sort_by_key(|clip| clip.start);
        if next.tracks != expected
            || next.markers != project.timeline.markers
            || next.captions != project.timeline.captions
            || next.camera != project.timeline.camera
        {
            return Err(EditError::UnsupportedGroup(
                "ordinary insertion would change existing content".into(),
            ));
        }
        project.timeline = next;
        Ok(id)
    }
}

#[cfg(test)]
#[path = "media_placement/tests.rs"]
mod tests;

#[path = "media_placement/focused.rs"]
mod focused;
pub(super) use focused::PreparedFocusedPlacement;
