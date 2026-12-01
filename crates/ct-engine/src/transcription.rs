//! Strict source preparation and exact segment admission for reviewed captions.
//! The application, worker/process lifetime and model mutation are separate.
use ct_model::Time;

mod mapping;
mod source;
pub use mapping::{ClipClock, Cue, admit_segments, admit_segments_with_limit};
pub use source::{PreparedAudio, read_audio, read_audio_with_limit};

pub const SAMPLE_RATE: u32 = 16_000;
pub const MAX_SOURCE_FRAMES: u64 = 9_600_000;
/// Two hours at 16 kHz: the complete-source and retained budget of long sources,
/// which the application recognizes in windows of at most the extended request.
pub const MAX_LONG_FRAMES: u64 = 115_200_000;
pub const MAX_REQUEST_FRAMES: u64 = 960_000;
pub const TICKS_PER_SAMPLE: i128 = 44_100;
pub const MAX_SEGMENTS: usize = 4_096;
pub const MAX_TEXT_BYTES: usize = 1_048_576;
pub const MAX_SEGMENT_TEXT_BYTES: usize = 65_536;

/// A caller must explicitly select the larger retained request budget. This does
/// not change complete-source admission or authorize a recognizer/backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RequestLimit {
    #[default]
    Standard60,
    Extended600,
    /// A complete source of up to two hours, retained whole. Never sent to a
    /// recognizer in one request; the caller splits it into extended windows.
    Long7200,
}

pub const DEFAULT_REQUEST_LIMIT: RequestLimit = RequestLimit::Standard60;

impl RequestLimit {
    pub const fn frames(self) -> u64 {
        match self {
            Self::Standard60 => MAX_REQUEST_FRAMES,
            Self::Extended600 => 9_600_000,
            Self::Long7200 => MAX_LONG_FRAMES,
        }
    }

    /// The complete decoded source this budget admits, before any crop.
    pub const fn source_frames(self) -> u64 {
        match self {
            Self::Standard60 | Self::Extended600 => MAX_SOURCE_FRAMES,
            Self::Long7200 => MAX_LONG_FRAMES,
        }
    }

    pub(crate) fn exceeded(self) -> Error {
        match self {
            Self::Standard60 => Error::RequestFrameLimit,
            Self::Extended600 => Error::ExtendedRequestFrameLimit,
            Self::Long7200 => Error::LongFrameLimit,
        }
    }

    pub(crate) fn source_exceeded(self) -> Error {
        match self {
            Self::Standard60 | Self::Extended600 => Error::FrameLimit,
            Self::Long7200 => Error::LongFrameLimit,
        }
    }
}

/// Exact indices in the uploaded cropped 16k PCM, after the helper has restored
/// VAD span offsets within that upload. These are NOT absolute source indices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawSegment {
    pub start_sample: i64,
    pub end_sample: i64,
    pub text: String,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cancelled")]
    Cancelled,
    #[error(transparent)]
    Media(#[from] ct_media::MediaError),
    #[error("the complete decoded source exceeds 600 seconds at 16 kHz")]
    FrameLimit,
    #[error("the retained source request exceeds 60 seconds at 16 kHz")]
    RequestFrameLimit,
    #[error("the retained source request exceeds 600 seconds at 16 kHz")]
    ExtendedRequestFrameLimit,
    #[error("the complete decoded source exceeds two hours at 16 kHz")]
    LongFrameLimit,
    #[error("cannot allocate bounded transcription preparation storage")]
    Allocation,
    #[error("the source has no decoded audio")]
    NoAudio,
    #[error("invalid source crop")]
    InvalidCrop,
    #[error("the source crop contains no sample anchors")]
    EmptyCrop,
    #[error("decoded audio coverage or preparation identity does not match")]
    CoverageMismatch,
    #[error("transcription requires mono or stereo input")]
    UnsupportedChannelLayout,
    #[error("decoded audio contains a nonfinite sample")]
    NonfiniteSample,
    #[error("time is outside the supported integer clock")]
    TimeOverflow,
    #[error("invalid positive-speed clip clock")]
    InvalidClipClock,
    #[error("too many recognizer segments")]
    SegmentLimit,
    #[error("recognizer segment text exceeds the admission budget")]
    TextLimit,
    #[error("invalid recognizer segment at index {0}")]
    InvalidSegment(usize),
}

pub(crate) fn frame_time(origin: Time, frame: u64) -> Result<Time, Error> {
    let ticks = i128::from(origin.ticks())
        .checked_add(
            i128::from(frame)
                .checked_mul(TICKS_PER_SAMPLE)
                .ok_or(Error::TimeOverflow)?,
        )
        .ok_or(Error::TimeOverflow)?;
    i64::try_from(ticks)
        .map(Time)
        .map_err(|_| Error::TimeOverflow)
}

pub(crate) fn check_cancelled(cancelled: &dyn Fn() -> bool) -> Result<(), Error> {
    if cancelled() {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests;

// Standalone harness only. Installed ct-engine already exposes this test module.
