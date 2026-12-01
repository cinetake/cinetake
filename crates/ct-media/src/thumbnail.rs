//! Thumbnails for the media bin and the timeline.

use std::path::Path;

use ct_model::Time;

use crate::error::{MediaError, Result};
use crate::video::{VideoDecoder, VideoFrame};

/// Decodes the frame shown at `at` and scales it to fit into `max_w × max_h`.
pub fn thumbnail(path: &Path, at: Time, max_w: u32, max_h: u32) -> Result<VideoFrame> {
    thumbnail_stream(path, None, at, max_w, max_h)
}

/// Like [`thumbnail_stream`], but upright: `rotation` is the stream's clockwise
/// display rotation, and the frame fits `max_w × max_h` as displayed.
pub fn thumbnail_display(
    path: &Path,
    stream: Option<usize>,
    at: Time,
    rotation: i32,
    max_w: u32,
    max_h: u32,
) -> Result<VideoFrame> {
    let rotation = crate::thumbnail_strip::quarter_turn(rotation);
    let (w, h) = crate::thumbnail_strip::coded_bounds(rotation, [max_w, max_h]);
    let frame = thumbnail_stream(path, stream, at, w, h)?;
    Ok(crate::thumbnail_strip::rotate(frame, rotation))
}

/// Uses an explicit container video stream, or FFmpeg's best stream for `None`.
pub fn thumbnail_stream(
    path: &Path,
    stream: Option<usize>,
    at: Time,
    max_w: u32,
    max_h: u32,
) -> Result<VideoFrame> {
    let mut decoder = VideoDecoder::open(path, stream)?;
    decoder.set_max_output_size(Some((max_w, max_h)));
    match decoder.frame_at(at)? {
        Some(frame) => Ok(frame),
        // Seeking past the end: fall back to the first frame.
        None => {
            decoder.seek(Time::ZERO)?;
            decoder
                .next_frame()?
                .ok_or_else(|| MediaError::Unsupported(format!("{}: no frames", path.display())))
        }
    }
}
