//! Media I/O on top of FFmpeg.
//!
//! - [`probe`]: read container and stream metadata.
//! - [`VideoDecoder`]: frame-accurate seeking and RGBA output at any size.
//! - [`AudioDecoder`]: decoding plus resampling to interleaved `f32`.
//! - [`thumbnail`], [`waveform`]: helpers for the media bin and the timeline.
//! - [`premultiply`], [`scale_premultiplied`]: scaling pictures with transparency.

mod alpha;
mod audio;
mod colour;
pub use colour::with_bt709;
pub mod editing_copy;
mod encode;
mod encode_pass;
pub use encode_pass::{EncoderPass, WriterOptions, supports_two_pass};
mod error;
mod export_options;
pub use export_options::{Container, MetadataSupport, MuxOptions};
mod gif;
pub mod image_sequence;
mod layout;
pub use layout::{
    AudioLayout, StreamExtent, StreamLayout, VideoLayout, stream_extents, stream_layout,
};
mod probe;
pub mod proxy;
pub mod recording_presentation;
mod recording_repair;
pub mod restricted_input;
pub use recording_repair::{RepairReport, RepairedStream, repair_recording};
mod recording;
pub use recording::{RecordingProgress, RecordingStreamProgress};
mod subtitles;
/// FFmpeg command-line tools for unit-test fixtures (one module for all tests).
#[cfg(test)]
#[path = "../../../tools/test_support/ffmpeg.rs"]
mod test_ffmpeg;
mod thumbnail;
mod thumbnail_strip;
mod timebase;
mod video;
mod waveform;
pub use subtitles::{SubtitleCodec, SubtitleCue, SubtitleTrack};

pub use alpha::{premultiply, scale_premultiplied, unpremultiply};
pub use audio::{
    AudioChunk, AudioDecodeFailure, AudioDecodePolicy, AudioDecoder, AudioTimingError,
    AudioTimingEvidence, AudioTimingPrecision,
};
pub use encode::{
    AudioSettings, AudioStream, Chapter, InputFormat, MediaWriter, RateControl, VideoSettings,
    VideoStream, video_encoder_available,
};
pub use error::{MediaError, Result};
pub use gif::GifWriter;
pub use probe::{probe, probe_cancellable};
pub use thumbnail::{thumbnail, thumbnail_display, thumbnail_stream};
pub use thumbnail_strip::ThumbnailDecoder;
pub use video::{FrameAt, Skip, VideoDecoder, VideoFrame, VideoObservationError};
pub use waveform::{Waveform, waveform};

pub use ffmpeg_next as ffmpeg;

use std::sync::Once;

/// Initializes FFmpeg once per process. Called by every entry point.
pub fn init() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        if let Err(err) = ffmpeg::init() {
            log::error!("FFmpeg initialization failed: {err}");
        }
        ffmpeg::util::log::set_level(ffmpeg::util::log::Level::Error);
    });
}

/// Version string of the loaded FFmpeg libraries, e.g. "avcodec 62.11.100".
pub fn ffmpeg_version() -> String {
    init();
    let v = ffmpeg::codec::version();
    format!("avcodec {}.{}.{}", v >> 16, (v >> 8) & 0xff, v & 0xff)
}
