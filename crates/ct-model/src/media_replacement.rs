//! Atomic replacement of a media-table entry without rewriting timeline edits.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::matte::MatteSource;
use crate::{Clip, ClipSource, MediaId, MediaInfo, Project, Time};

/// Sidecars are never inherited from an unrelated file implicitly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CursorPolicy {
    Keep,
    Remove,
    Replace(PathBuf),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MediaReplacementError {
    #[error("the media entry no longer exists")]
    NotFound,
    #[error("incompatible media")]
    Incompatible,
    #[error("a required stream cannot be matched")]
    MissingStream,
    #[error("the new source is too short")]
    TooShort,
}

type Result<T> = std::result::Result<T, MediaReplacementError>;

impl Project {
    /// Keeps every edit and local group clock intact. All references are checked
    /// before the first mutation, including frozen frames and media mattes.
    pub fn replace_media(
        &mut self,
        id: MediaId,
        path: PathBuf,
        info: MediaInfo,
        cursor: CursorPolicy,
    ) -> Result<()> {
        let old = self.media(id).ok_or(MediaReplacementError::NotFound)?;
        let cursor = match cursor {
            CursorPolicy::Keep => old.cursor.clone(),
            CursorPolicy::Remove => None,
            CursorPolicy::Replace(path) => Some(path),
        };
        let clips = self.timeline.clips_recursive();
        let mut updates = HashMap::new();
        for item in &self.media {
            if item.id == id || item.path == path {
                let mut current = info.clone();
                let streams =
                    ReplacementStreams::checked(item.id, &item.info, &mut current, &clips)?;
                updates.insert(item.id, (streams, current));
            }
        }
        self.timeline.for_each_clip_mut(|clip| {
            if let Some((streams, _)) = clip.source.media_id().and_then(|id| updates.get(&id)) {
                streams.apply(clip);
            }
        });
        for item in &mut self.media {
            let Some((_, info)) = updates.remove(&item.id) else {
                continue;
            };
            let old = item.clone();
            // The item's statement about where its content comes from stays: it
            // belongs to the item, whatever file the item is pointed at.
            item.info = info;
            if item.id == id {
                item.name = path
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                item.path = path.clone();
                item.cursor.clone_from(&cursor);
            }
            if *item != old {
                self.media_replacements.record(&old, item);
            }
        }
        Ok(())
    }
}

pub(crate) struct ReplacementStreams {
    video: HashMap<usize, usize>,
    audio: HashMap<usize, usize>,
    source_len: Option<Time>,
}

impl ReplacementStreams {
    /// Validate every read before applying stream/length changes. The returned
    /// metadata order also preserves the first video used by media mattes.
    pub(crate) fn checked(
        id: MediaId,
        old: &MediaInfo,
        info: &mut MediaInfo,
        clips: &[&Clip],
    ) -> Result<Self> {
        if old.kind().is_none()
            || old.kind() != info.kind()
            || (!info.is_still_image && info.duration <= Time::ZERO)
        {
            return Err(MediaReplacementError::Incompatible);
        }
        // The primary video for a matte may have been moved to the front of
        // the saved metadata. Ordinal fallback uses physical container order.
        let videos = StreamRoles::new(&old.video, &info.video, |s| (s.index, s.title.as_deref()));
        let audios = StreamRoles::new(&old.audio, &info.audio, |s| (s.index, s.title.as_deref()));
        let mut video = HashMap::new();
        let mut audio = HashMap::new();
        let mut matte_primary = None;
        for &clip in clips {
            if let ClipSource::Media {
                media,
                video_stream,
                audio_stream,
            } = &clip.source
                && *media == id
            {
                if let Some(index) = video_stream {
                    let mapped = videos.map(*index)?;
                    video.insert(*index, mapped);
                }
                if let Some(index) = audio_stream {
                    let mapped = audios.map(*index)?;
                    audio.insert(*index, mapped);
                }
                check_clock(clip, info, old.duration, false)?;
                if !info.is_still_image
                    && clip
                        .effects
                        .freeze
                        .is_some_and(|f| f.frame >= info.duration)
                {
                    return Err(MediaReplacementError::TooShort);
                }
            }
            if clip
                .effects
                .matte
                .is_some_and(|m| m.source == MatteSource::Media(id))
            {
                let index = old
                    .video
                    .first()
                    .ok_or(MediaReplacementError::MissingStream)?
                    .index;
                let mapped = videos.map(index)?;
                video.insert(index, mapped);
                matte_primary = Some(mapped);
                check_clock(clip, info, old.duration, true)?;
            }
        }
        // Two distinct old roles must never accidentally turn into the same stream.
        for mapping in [&video, &audio] {
            let mut values: Vec<_> = mapping.values().collect();
            values.sort_unstable();
            values.dedup();
            if values.len() != mapping.len() {
                return Err(MediaReplacementError::MissingStream);
            }
        }
        if let Some(index) = matte_primary {
            // Media mattes read the primary video stream. Keep its role after a
            // replacement whose container interleaves camera/screen differently.
            let position = info.video.iter().position(|s| s.index == index).unwrap();
            info.video.swap(0, position);
        }
        Ok(Self {
            video,
            audio,
            source_len: (!info.is_still_image).then_some(info.duration),
        })
    }

    pub(crate) fn apply(&self, clip: &mut Clip) {
        if let ClipSource::Media {
            video_stream,
            audio_stream,
            ..
        } = &mut clip.source
        {
            *video_stream = video_stream.map(|index| self.video[&index]);
            *audio_stream = audio_stream.map(|index| self.audio[&index]);
            clip.source_len = self.source_len;
        }
    }
}

fn check_clock(clip: &Clip, info: &MediaInfo, old_duration: Time, matte: bool) -> Result<()> {
    if info.is_still_image {
        return Ok(());
    }
    // Transitions may read past a cut. Preserve all available outgoing handles;
    // sources that already held their last frame keep that established behavior.
    // Cap at the old source end before comparing clocks that can exceed Time.
    let handle = clip
        .transitions
        .end
        .as_ref()
        .map_or(0, |t| clip.speed.source_len_wide(t.duration));
    let needed =
        (i128::from(clip.source_in.ticks()) + clip.speed.source_len_wide(clip.duration) + handle)
            .min(i128::from(old_duration.ticks()));
    if (!matte && clip.source_in >= info.duration) || needed > i128::from(info.duration.ticks()) {
        Err(MediaReplacementError::TooShort)
    } else {
        Ok(())
    }
}

type StreamRole<'a> = (usize, Option<&'a str>);

struct StreamRoles<'a> {
    old: Vec<StreamRole<'a>>,
    new: Vec<StreamRole<'a>>,
}

impl<'a> StreamRoles<'a> {
    fn new<T>(old: &'a [T], new: &'a [T], fields: impl Fn(&'a T) -> StreamRole<'a>) -> Self {
        let ordered = |streams: &'a [T]| {
            let mut roles: Vec<_> = streams.iter().map(&fields).collect();
            roles.sort_unstable_by_key(|role| role.0);
            roles
        };
        Self {
            old: ordered(old),
            new: ordered(new),
        }
    }

    fn map(&self, index: usize) -> Result<usize> {
        let position = self
            .old
            .iter()
            .position(|s| s.0 == index)
            .ok_or(MediaReplacementError::MissingStream)?;
        let role = self.old[position].1.filter(|s| !s.trim().is_empty());
        if let Some(role) = role {
            let ordinal = self.old[..position]
                .iter()
                .filter(|s| crate::media::stream_title::matches(s.1, role))
                .count();
            if let Some(matched) = self
                .new
                .iter()
                .filter(|s| crate::media::stream_title::matches(s.1, role))
                .nth(ordinal)
            {
                return Ok(matched.0);
            }
            // A replacement with named roles must not substitute another named role.
            if self
                .new
                .iter()
                .any(|s| s.1.is_some_and(|name| !name.trim().is_empty()))
            {
                return Err(MediaReplacementError::MissingStream);
            }
        }
        self.new
            .get(position)
            .map(|s| s.0)
            .ok_or(MediaReplacementError::MissingStream)
    }
}
