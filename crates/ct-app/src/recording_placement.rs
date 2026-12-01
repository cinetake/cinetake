//! Places a finished recording on the timeline (SPEC R11): every recorded stream becomes
//! its own clip on its own track.
//!
//! The screen picture goes onto the lowest track, each audio stream of the screen file
//! (microphone, system audio, any other) onto a track of its own above it, and the
//! webcam picture onto a track above those as a picture-in-picture. All parts start
//! together at the same source time and share the recording's link and one sync group
//! (inserted one by one with the link, they join one, see [`ct_model::Clip::sync_group`]),
//! so speed, freeze and hold commands on any part take the whole recording along (see
//! [`ct_model::Timeline::linked_partners`]), and so do cutting, deleting, ripple
//! deleting, moving, trimming and copying, while ripple and magnetic packing carry all
//! parts along (see [`ct_model::Timeline::edit_group_ids`]); the placement selects
//! all of them. A recording of one part forms no group.
//!
//! The parts get no explicit edit link (E13): its coupled selection would make the
//! single-clip tools (canvas handles, crop, cursor editing, motion paths, freeze
//! regions) unavailable on the screen and webcam pictures. A click selects one part;
//! Unlink takes a part out of the recording, and Link stays available for the user.

use std::collections::HashSet;

use ct_model::media::stream_title;
use ct_model::timeline::DEFAULT_STILL_DURATION;
use ct_model::{
    Clip, ClipId, ClipMarker, ClipSource, EditError, EditResult, LinkId, MediaId, MediaItem,
    Project, Time, Timeline, VideoStreamInfo,
};

use crate::recording_layout::{picture_in_picture, recorded_sound_track, webcam_track};

/// Localized part names, supplied at the UI boundary. They name the tracks a placement
/// creates (the clips show their file names).
#[derive(Debug, Clone)]
pub struct RecordingLabels {
    pub screen: String,
    pub microphone: String,
    pub system_audio: String,
    pub camera: String,
    /// Audio streams without a known title.
    pub audio: String,
}

impl RecordingLabels {
    /// The part names in the UI language.
    pub fn localized() -> Self {
        Self::from_messages(ct_i18n::tr)
    }

    /// The part names in the language of `translator`.
    pub fn in_language(translator: &ct_i18n::Translator) -> Self {
        Self::from_messages(|id| translator.format(id, None))
    }

    fn from_messages(message: impl Fn(&str) -> String) -> Self {
        Self {
            screen: message("recording-part-screen"),
            microphone: message("recording-part-microphone"),
            system_audio: message("recording-part-system-audio"),
            camera: message("recording-part-camera"),
            audio: message("recording-part-audio"),
        }
    }
}

/// The clips one placement created.
#[derive(Debug, PartialEq)]
pub struct PlacedRecording {
    /// The screen picture; it alone carries the recording markers.
    pub screen: ClipId,
    /// The webcam picture, when the webcam file has one.
    pub camera: Option<ClipId>,
    /// Every part: the screen, its audio streams in file order, then the webcam picture
    /// and any audio streams of the webcam file.
    pub clips: Vec<ClipId>,
    /// Where all parts start: the end of the timeline, or earlier when a magnetic lowest
    /// track packs the screen.
    pub start: Time,
    /// The files whose length could not be read (a recording whose writer stopped
    /// before storing it): their parts got an assumed length, see [`place`].
    pub unknown_length: Vec<MediaId>,
}

/// How long the parts of one file are, and how much of the file they may play.
#[derive(Debug, Clone, Copy)]
struct Length {
    duration: Time,
    source_len: Option<Time>,
}

impl Length {
    /// The stored length of `item`, if it has one.
    fn of(item: &MediaItem) -> Option<Self> {
        (item.info.duration > Time::ZERO).then_some(Self {
            duration: item.info.duration,
            source_len: Some(item.info.duration),
        })
    }
}

/// Places the recording `screen` with its optional `webcam` file at the end of the
/// timeline. All or nothing: on an error the project is unchanged. The caller wraps this
/// in one editor command (one undo step) and offers the quick layout afterwards.
/// Existing tracks keep their properties, names and clips; created tracks are neutral.
/// Blank tracks (created, or unnamed and empty) are named after the part they receive,
/// and later recordings prefer the tracks named after their parts. The clips keep no
/// name of their own, so they show their file names.
///
/// A file without a stored length never keeps the recording off the timeline: its parts
/// take the other file's length, both recorded over the same time, or else the default
/// length of clips without one with the end of the media left open, as for any such
/// file. [`PlacedRecording::unknown_length`] names those files.
pub fn place(
    project: &mut Project,
    screen: MediaId,
    webcam: Option<MediaId>,
    markers: &[ClipMarker],
    labels: &RecordingLabels,
) -> EditResult<PlacedRecording> {
    let item = project.media(screen).ok_or(EditError::NotFound)?;
    let video = video_stream(item, stream_title::SCREEN).ok_or(EditError::NotFound)?;
    let webcam = webcam
        .filter(|id| *id != item.id)
        .and_then(|id| project.media(id))
        .or_else(|| {
            item.info
                .video
                .iter()
                .any(|candidate| {
                    candidate.index != video.index
                        && stream_title::matches(candidate.title.as_deref(), stream_title::WEBCAM)
                })
                .then_some(item)
        });
    let known = Length::of(item).or_else(|| webcam.and_then(Length::of));
    let length = |item: &MediaItem| {
        Length::of(item).or(known).unwrap_or(Length {
            duration: DEFAULT_STILL_DURATION,
            source_len: None,
        })
    };
    let unknown_length = std::iter::once(item)
        .chain(webcam.filter(|camera| camera.id != item.id))
        .filter(|item| Length::of(item).is_none())
        .map(|item| item.id)
        .collect();
    let mut timeline = project.timeline.clone();
    if timeline.tracks.is_empty() {
        timeline.add_track(0);
    }
    let link = Some(timeline.new_link_id());
    let mut clip = part(item, length(item), timeline.end(), Some(video.index), None);
    clip.link = link;
    clip.markers = markers.to_vec();
    claim(&mut timeline, 0, &labels.screen);
    let screen = timeline.insert_clip(0, clip)?;
    // A magnetic lowest track packs the screen, so it may start before the end.
    let start = timeline
        .clip(screen)
        .expect("the screen was inserted")
        .start;
    let mut clips = vec![screen];
    let sound = |item| (item, length(item), start, link);
    place_sounds(&mut timeline, sound(item), labels, &mut clips)?;
    let mut camera = None;
    if let Some(camera_item) = webcam {
        if let Some(video) = video_stream(camera_item, stream_title::WEBCAM) {
            let mut clip = part(
                camera_item,
                length(camera_item),
                start,
                Some(video.index),
                None,
            );
            clip.link = link;
            clip.transform = picture_in_picture(display_size(video), project.settings.canvas);
            let end = start
                .checked_add(clip.duration)
                .ok_or(EditError::InvalidTime)?;
            let track =
                webcam_track(&timeline.tracks, start, end, &labels.camera).unwrap_or_else(|| {
                    // On top, so nothing covers the picture.
                    let top = timeline.tracks.len();
                    timeline.add_track(top);
                    top
                });
            claim(&mut timeline, track, &labels.camera);
            let id = timeline.insert_clip(track, clip)?;
            camera = Some(id);
            clips.push(id);
        }
        // A legacy separate file keeps any sound it contains. A common file's
        // sounds were already placed once above the screen picture.
        if camera_item.id != item.id {
            place_sounds(&mut timeline, sound(camera_item), labels, &mut clips)?;
        }
    }
    timeline.validate().map_err(EditError::UnsupportedGroup)?;
    project.timeline = timeline;
    Ok(PlacedRecording {
        screen,
        camera,
        clips,
        start,
        unknown_length,
    })
}

/// Places every audio stream of `item` (once, in file order) as an audio-only part
/// `length` long from `start`, each on a track of its own. A created track goes
/// directly above the part placed before, so the parts keep the file's order.
fn place_sounds(
    timeline: &mut Timeline,
    (item, length, start, link): (&MediaItem, Length, Time, Option<LinkId>),
    labels: &RecordingLabels,
    clips: &mut Vec<ClipId>,
) -> EditResult<()> {
    let mut seen = HashSet::new();
    for stream in &item.info.audio {
        if !seen.insert(stream.index) {
            continue;
        }
        let name = match stream.title.as_deref() {
            title if stream_title::matches(title, stream_title::MICROPHONE) => &labels.microphone,
            title if stream_title::matches(title, stream_title::SYSTEM_AUDIO) => {
                &labels.system_audio
            }
            Some(title) if !title.trim().is_empty() => title,
            _ => &labels.audio,
        };
        let mut clip = part(item, length, start, None, Some(stream.index));
        clip.link = link;
        let end = start
            .checked_add(clip.duration)
            .ok_or(EditError::InvalidTime)?;
        let track = recorded_sound_track(&timeline.tracks, start, end, name).unwrap_or_else(|| {
            let previous = clips.last().and_then(|id| timeline.find(*id));
            let above = previous.map_or(1, |at| at.track + 1);
            timeline.add_track(above);
            above.min(timeline.tracks.len() - 1)
        });
        claim(timeline, track, name);
        clips.push(timeline.insert_clip(track, clip)?);
    }
    Ok(())
}

/// One part of a recording: the file from its start, `length` long, playing only the
/// given streams.
fn part(
    item: &MediaItem,
    length: Length,
    start: Time,
    video: Option<usize>,
    audio: Option<usize>,
) -> Clip {
    Clip::new(
        start,
        length.duration,
        ClipSource::Media {
            media: item.id,
            video_stream: video,
            audio_stream: audio,
        },
        Time::ZERO,
        length.source_len,
    )
}

/// The video stream titled `title`, otherwise the first one.
fn video_stream<'a>(item: &'a MediaItem, title: &str) -> Option<&'a VideoStreamInfo> {
    let video = &item.info.video;
    video
        .iter()
        .find(|stream| stream_title::matches(stream.title.as_deref(), title))
        .or_else(|| video.first())
}

/// The picture size of `video` as displayed (rotation applied).
fn display_size(video: &VideoStreamInfo) -> [u32; 2] {
    video.display_size()
}

/// Names the track at `index` after the part it receives when it is blank: unnamed and
/// empty (a created track, or one of a new project). Tracks with a name or with content
/// keep theirs.
fn claim(timeline: &mut Timeline, index: usize, name: &str) {
    let track = &mut timeline.tracks[index];
    if track.name.is_none() && track.clips.is_empty() {
        track.name = Some(name.to_owned());
    }
}

#[cfg(test)]
mod tests;
