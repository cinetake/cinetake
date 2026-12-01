use super::*;
use crate::media_library::EntryStatus;
use crate::scoped_editor::EditorOwner;
use ct_engine::transcription::{ClipClock, MAX_LONG_FRAMES, RequestLimit, SAMPLE_RATE};
use ct_model::captions::CaptionTrack;
use ct_model::{Clip, ClipId, ClipSource, MediaItem};

/// The longest source Turbo admits: two hours, the engine's long budget.
pub(super) const LONG_SOURCE_MILLIS: i64 = (MAX_LONG_FRAMES / SAMPLE_RATE as u64 * 1000) as i64;

pub(super) fn eligible(app: &EditorApp) -> Option<(&Clip, &MediaItem, usize, u64)> {
    let [id] = app.state.selection.as_slice() else {
        return None;
    };
    if app.is_focused_scope_locked() || app.is_dragging_edit() {
        return None;
    }
    let at = app.project().timeline.find(*id)?;
    let track = &app.project().timeline.tracks[at.track];
    let clip = &track.clips[at.index];
    if track.locked || clip.is_still() {
        return None;
    }
    let ClipSource::Media {
        media,
        video_stream,
        audio_stream: Some(stream),
    } = clip.source
    else {
        return None;
    };
    let item = app.project().media(media)?;
    let profile = app.transcription_review.profile();
    // Turbo recognizes a longer source in windows; other profiles keep 600 s.
    let max_source = if profile == backend::ModelProfile::LargeV3TurboQ8 {
        LONG_SOURCE_MILLIS
    } else {
        600_000
    };
    // The clip already owns a GLOBAL audio index; metadata order is not authority.
    let audio = item.info.audio.iter().find(|audio| audio.index == stream)?;
    if video_stream.is_some_and(|index| !item.info.video.iter().any(|video| video.index == index))
        || item.info.is_still_image
        || !(1..=2).contains(&audio.channels)
        || item.info.duration <= Time::ZERO
        || item.info.duration > Time::from_millis(max_source)
    {
        return None;
    }
    // Preserve short-source EOF intersection; longer sources require a bounded
    // selected source span, including speed, before beginning a full decode.
    let intersection_limit =
        if app.transcription_review.profile() == backend::ModelProfile::TurboWordPoints {
            20_000
        } else {
            60_000
        };
    if item.info.duration > Time::from_millis(intersection_limit) {
        let crop = ClipClock::from_clip(clip).ok()?.source_range().ok()?;
        let span = if profile == backend::ModelProfile::LargeV3TurboQ8 {
            LONG_SOURCE_MILLIS
        } else {
            profile.max_source_span_millis()
        };
        if i128::from(crop.end.ticks()) - i128::from(crop.start.ticks())
            > i128::from(Time::from_millis(span).ticks())
        {
            return None;
        }
    }
    let entry = app.media.get(media)?;
    if entry.status != EntryStatus::Ready
        || entry.path != item.path
        || entry.info.as_ref() != Some(&item.info)
    {
        return None;
    }
    Some((clip, item, stream, entry.generation()))
}

pub(super) struct Stamp {
    document: u64,
    editor: EditorOwner,
    epoch: u64,
    revision: u64,
    scope: Vec<ClipId>,
    pub(super) clip: Clip,
    pub(super) media: MediaItem,
    generation: u64,
    stream: usize,
    pub(super) destination: CaptionTrack,
    runtime: Arc<backend::RuntimeConfig>,
    language: backend::Language,
    source_file: worker::SourceSnapshot,
    model_file: worker::SourceSnapshot,
    vad_file: worker::SourceSnapshot,
    clock: ClipClock,
    crop: std::ops::Range<Time>,
    end: Time,
}

impl Stamp {
    pub(super) fn capture(app: &EditorApp) -> Result<Self, String> {
        let (clip, media, stream, generation) = eligible(app).ok_or("cap-generate-source-limit")?;
        let runtime = Arc::clone(
            app.transcription_review
                .runtime
                .as_ref()
                .ok_or("cap-generate-setup")?,
        );
        if runtime.profile() != app.transcription_review.profile() {
            return Err("cap-generate-setup".into());
        }
        let clock = ClipClock {
            start: clip.start,
            source_in: clip.source_in,
            duration: clip.duration,
            speed_ppm: clip.speed.ppm(),
        };
        let crop = clock.source_range().map_err(|error| error.to_string())?;
        let end = clip
            .start
            .ticks()
            .checked_add(clip.duration.ticks())
            .map(Time)
            .ok_or("cap-generate-source-limit")?;
        let source_file =
            worker::SourceSnapshot::capture(&media.path).map_err(|error| error.to_string())?;
        let model_file = worker::SourceSnapshot::capture(runtime.model_path())
            .map_err(|error| error.to_string())?;
        let vad_file = worker::SourceSnapshot::capture(runtime.vad_path())
            .map_err(|error| error.to_string())?;
        Ok(Self {
            document: app.doc.instance_id(),
            editor: app.doc.editor.owner(),
            epoch: app.doc.editor.identity_epoch(),
            revision: app.doc.editor.revision(),
            scope: app.doc.editor.path().to_vec(),
            clip: clip.clone(),
            media: media.clone(),
            generation,
            stream,
            destination: app.project().timeline.captions.clone(),
            language: app.transcription_review.language,
            runtime,
            source_file,
            model_file,
            vad_file,
            clock,
            crop,
            end,
        })
    }

    pub(super) fn current(&self, app: &EditorApp) -> bool {
        let Some((clip, media, stream, generation)) = eligible(app) else {
            return false;
        };
        self.document == app.doc.instance_id()
            && self.editor == app.doc.editor.owner()
            && self.epoch == app.doc.editor.identity_epoch()
            && self.revision == app.doc.editor.revision()
            && self.scope == app.doc.editor.path()
            && self.clip == *clip
            && self.media == *media
            && self.generation == generation
            && self.stream == stream
            && self.destination == app.project().timeline.captions
            && self.language == app.transcription_review.language
            && self.runtime.profile() == app.transcription_review.profile()
            && app
                .transcription_review
                .runtime
                .as_ref()
                .is_some_and(|runtime| Arc::ptr_eq(runtime, &self.runtime))
    }

    pub(super) fn files_current(&self) -> bool {
        self.source_file.matches(&self.media.path)
            && self.model_file.matches(self.runtime.model_path())
            && self.vad_file.matches(self.runtime.vad_path())
    }

    pub(super) fn end(&self) -> Time {
        self.end
    }

    /// Turbo recognizes a source or crop beyond 600 s in windows under the long
    /// budget; everything else keeps its profile's own request budget.
    pub(super) fn limit(&self) -> RequestLimit {
        let profile = self.runtime.profile();
        let extended = Time::from_millis(600_000);
        let span = i128::from(self.crop.end.ticks()) - i128::from(self.crop.start.ticks());
        if profile == backend::ModelProfile::LargeV3TurboQ8
            && (self.media.info.duration > extended || span > i128::from(extended.ticks()))
        {
            RequestLimit::Long7200
        } else {
            profile.request_limit()
        }
    }

    pub(super) fn request(&self) -> worker::Request {
        worker::Request {
            limit: self.limit(),
            path: self.media.path.clone(),
            stream: self.stream,
            crop: self.crop.clone(),
            clock: self.clock,
            runtime: self.runtime.as_ref().clone(),
            language: self.language,
        }
    }
}

#[cfg(test)]
mod profile_tests;
