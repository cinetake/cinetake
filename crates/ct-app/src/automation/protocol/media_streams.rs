//! Bounded saved GLOBAL stream metadata; not stream validity or source authority.
use super::{DocumentRef, FrameRateInfo, MediaNullable, U64};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum MediaStreamInfo {
    Video {
        /// Saved GLOBAL index, never a filtered vector/page ordinal.
        index: U64,
        width: U64,
        height: U64,
        rotation: i32,
        frame_rate: MediaNullable<FrameRateInfo>,
        title: MediaNullable<String>,
        title_truncated: bool,
    },
    Audio {
        /// Saved GLOBAL index, never a filtered vector/page ordinal.
        index: U64,
        sample_rate: U64,
        channels: U64,
        title: MediaNullable<String>,
        title_truncated: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MediaStreamsInspection {
    pub document: DocumentRef,
    pub media: U64,
    pub stream_count: U64,
    /// Saved video-vector order, followed by saved audio-vector order.
    pub streams: Vec<MediaStreamInfo>,
    pub next_offset: Option<U64>,
}
