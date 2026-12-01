//! Media metadata: what the project knows about an imported file.
//!
//! The media layer (`ct-media`) fills these structures by probing files; the project
//! stores them so it can be opened without re-probing every file.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

mod ids;
pub use ids::MediaIdReservations;

use crate::time::{FrameRate, Time};

/// Stable identifier of a media item within a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MediaId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MediaKind {
    Video,
    Audio,
    Image,
}

/// Stream titles written by the recorder; the editor uses them to arrange the
/// streams of a recording on the timeline.
pub mod stream_title {
    pub const SCREEN: &str = "Screen";
    pub const MICROPHONE: &str = "Microphone";
    pub const SYSTEM_AUDIO: &str = "System audio";
    /// The camera picture, in the common recording or a legacy separate file.
    pub const WEBCAM: &str = "Webcam";
    /// A voice narration recorded onto the timeline.
    pub const NARRATION: &str = "Narration";

    /// Container titles may differ in capitalization or surrounding whitespace.
    pub fn matches(title: Option<&str>, role: &str) -> bool {
        title.is_some_and(|title| title.trim().eq_ignore_ascii_case(role.trim()))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoStreamInfo {
    /// Stream index inside the container.
    pub index: usize,
    pub width: u32,
    pub height: u32,
    /// `None` for still images and variable-rate streams without a declared rate.
    pub frame_rate: Option<FrameRate>,
    pub codec: String,
    pub pixel_format: String,
    /// Clockwise display rotation in degrees (0, 90, 180, 270).
    pub rotation: i32,
    pub bit_rate: Option<u64>,
    /// Optional stream title (e.g. "Screen", "Camera" in our own recordings).
    pub title: Option<String>,
}

impl VideoStreamInfo {
    /// Display size after the stream's own rotation metadata is applied.
    pub fn display_size(&self) -> [u32; 2] {
        if self.rotation.rem_euclid(180) == 90 {
            [self.height, self.width]
        } else {
            [self.width, self.height]
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioStreamInfo {
    pub index: usize,
    pub sample_rate: u32,
    pub channels: u16,
    pub codec: String,
    pub bit_rate: Option<u64>,
    /// Optional stream title (e.g. "Microphone", "System audio").
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaInfo {
    /// Container duration; zero for still images.
    pub duration: Time,
    /// Container format name as reported by the demuxer (e.g. "mov,mp4,m4a,3gp,3g2,mj2").
    pub container: String,
    pub video: Vec<VideoStreamInfo>,
    pub audio: Vec<AudioStreamInfo>,
    pub file_size: u64,
    /// True when the only video stream is a single picture (PNG, JPEG, …).
    pub is_still_image: bool,
}

impl MediaInfo {
    pub fn kind(&self) -> Option<MediaKind> {
        if self.is_still_image {
            Some(MediaKind::Image)
        } else if !self.video.is_empty() {
            Some(MediaKind::Video)
        } else if !self.audio.is_empty() {
            Some(MediaKind::Audio)
        } else {
            None
        }
    }

    /// Display size of the primary video stream, with rotation applied.
    pub fn display_size(&self) -> Option<[u32; 2]> {
        self.video.first().map(VideoStreamInfo::display_size)
    }

    /// Container stream indices need not be consecutive or match vector positions.
    pub fn video_stream(&self, index: usize) -> Option<&VideoStreamInfo> {
        self.video.iter().find(|stream| stream.index == index)
    }

    /// The input log belongs to the named screen, or the primary legacy video.
    /// A camera-only file cannot inherit screen input metadata accidentally.
    pub fn screen_stream(&self) -> Option<&VideoStreamInfo> {
        self.video
            .iter()
            .find(|stream| stream_title::matches(stream.title.as_deref(), stream_title::SCREEN))
            .or_else(|| {
                self.video.first().filter(|stream| {
                    !stream_title::matches(stream.title.as_deref(), stream_title::WEBCAM)
                })
            })
    }
}

/// An imported file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaItem {
    pub id: MediaId,
    pub path: PathBuf,
    pub name: String,
    pub info: MediaInfo,
    /// Cursor/input file recorded with this media (screen recordings).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<PathBuf>,
    /// What the source of the medium says about where its content comes from. It
    /// belongs to the item, not to the file: it stays when the item is pointed at
    /// another file, and goes wherever the item is copied. `None` for media the
    /// editor knows nothing about (recordings, files added by hand), which reads
    /// as unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<crate::provenance::Provenance>,
}

impl MediaItem {
    pub fn cursor_for_video(&self, index: usize) -> Option<&Path> {
        (self.info.screen_stream()?.index == index)
            .then_some(self.cursor.as_deref())
            .flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(video: bool, audio: bool, still: bool) -> MediaInfo {
        MediaInfo {
            duration: Time::from_seconds(1.0),
            container: "test".into(),
            video: video
                .then(|| VideoStreamInfo {
                    index: 0,
                    width: 1920,
                    height: 1080,
                    frame_rate: Some(FrameRate::FPS_30),
                    codec: "h264".into(),
                    pixel_format: "yuv420p".into(),
                    rotation: 0,
                    bit_rate: None,
                    title: None,
                })
                .into_iter()
                .collect(),
            audio: audio
                .then(|| AudioStreamInfo {
                    index: 1,
                    sample_rate: 48_000,
                    channels: 2,
                    codec: "aac".into(),
                    bit_rate: None,
                    title: None,
                })
                .into_iter()
                .collect(),
            file_size: 0,
            is_still_image: still,
        }
    }

    #[test]
    fn kind_detection() {
        assert_eq!(info(true, true, false).kind(), Some(MediaKind::Video));
        assert_eq!(info(false, true, false).kind(), Some(MediaKind::Audio));
        assert_eq!(info(true, false, true).kind(), Some(MediaKind::Image));
        assert_eq!(info(false, false, false).kind(), None);
    }

    #[test]
    fn rotation_swaps_display_size() {
        let mut i = info(true, false, false);
        assert_eq!(i.display_size(), Some([1920, 1080]));
        i.video[0].rotation = 90;
        assert_eq!(i.display_size(), Some([1080, 1920]));
        i.video[0].rotation = -90;
        assert_eq!(i.display_size(), Some([1080, 1920]));
    }

    #[test]
    fn serde_roundtrip() {
        let item = MediaItem {
            id: MediaId(7),
            path: "a/b.mp4".into(),
            name: "b.mp4".into(),
            info: info(true, true, false),
            cursor: None,
            provenance: None,
        };
        let json = serde_json::to_string(&item).unwrap();
        assert_eq!(serde_json::from_str::<MediaItem>(&json).unwrap(), item);
    }
}
