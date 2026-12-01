//! Explicit mux choices and validation shared by export callers.

use crate::{MediaError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Container {
    #[default]
    Mp4,
    Matroska,
    Mov,
    WebM,
    Avi,
    Gif,
    Wav,
    Mp3,
    Flac,
    Ogg,
}

impl Container {
    pub const fn format_name(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Matroska => "matroska",
            Self::Mov => "mov",
            Self::WebM => "webm",
            Self::Avi => "avi",
            Self::Gif => "gif",
            Self::Wav => "wav",
            Self::Mp3 => "mp3",
            Self::Flac => "flac",
            Self::Ogg => "ogg",
        }
    }
}

/// How much of a file's metadata FFmpeg's muxer for a container writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetadataSupport {
    /// Every key and its value.
    Keys,
    /// The `comment` alone: the container has a fixed list of fields, and no other
    /// key of the editor is among them.
    CommentOnly,
    /// Nothing at all.
    Nothing,
}

impl Container {
    /// What the file keeps of [`crate::WriterOptions::metadata`]. MP4 and MOV keep
    /// every key because the writer asks for free-form keys there; Matroska and
    /// WebM store names in upper case; RIFF files (WAV, AVI) have an INFO list of
    /// fixed fields; FFmpeg's GIF muxer writes no metadata.
    pub const fn metadata(self) -> MetadataSupport {
        match self {
            Self::Mp4
            | Self::Mov
            | Self::Matroska
            | Self::WebM
            | Self::Mp3
            | Self::Flac
            | Self::Ogg => MetadataSupport::Keys,
            Self::Wav | Self::Avi => MetadataSupport::CommentOnly,
            Self::Gif => MetadataSupport::Nothing,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MuxOptions {
    pub container: Container,
    pub fast_start: bool,
}

impl MuxOptions {
    pub fn validate(self) -> Result<()> {
        if self.fast_start && !matches!(self.container, Container::Mp4 | Container::Mov) {
            return Err(MediaError::Unsupported(
                "fast start requires MP4 or MOV".into(),
            ));
        }
        Ok(())
    }
}
