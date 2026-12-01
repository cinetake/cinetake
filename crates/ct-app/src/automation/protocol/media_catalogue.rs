//! Curated saved root-media observations, without paths or source permission.
use super::{DocumentRef, FrameRateInfo, I64, U64};
use serde::{Deserialize, Serialize};

/// Required nullable data. Missing does not silently mean no stream/metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MediaNullable<T> {
    None,
    Value(T),
}
impl<T> MediaNullable<T> {
    pub fn as_ref(&self) -> Option<&T> {
        match self {
            Self::None => None,
            Self::Value(value) => Some(value),
        }
    }
}
impl<T> From<Option<T>> for MediaNullable<T> {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::None, Self::Value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaCatalogueKind {
    Video,
    Audio,
    Image,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MediaVideoSummary {
    /// Saved GLOBAL file index, never a filtered vector ordinal.
    pub index: U64,
    pub width: U64,
    pub height: U64,
    /// Raw clockwise rotation metadata, not a synthesized display size.
    pub rotation: i32,
    pub frame_rate: MediaNullable<FrameRateInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MediaAudioSummary {
    /// Saved GLOBAL file index, never a filtered vector ordinal.
    pub index: U64,
    pub sample_rate: U64,
    pub channels: U64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MediaCatalogueItem {
    pub id: U64,
    pub name: String,
    pub name_truncated: bool,
    /// Raw declared container duration, including zero/negative observations.
    pub duration: I64,
    pub is_still_image: bool,
    pub kind: MediaNullable<MediaCatalogueKind>,
    pub video_count: U64,
    pub audio_count: U64,
    pub first_video: MediaNullable<MediaVideoSummary>,
    pub first_audio: MediaNullable<MediaAudioSummary>,
    /// Existing cache status only; not metadata matching or placement permission.
    pub ready: bool,
    /// Matching actual approved import snapshot in this session only.
    pub current_import: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MediaInspection {
    pub document: DocumentRef,
    pub media_count: U64,
    pub media: Vec<MediaCatalogueItem>,
    pub next_offset: Option<U64>,
}
