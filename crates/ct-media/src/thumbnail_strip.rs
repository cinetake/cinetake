//! A reusable selected-stream decoder for timeline filmstrips.
use crate::{MediaError, Result, VideoDecoder, VideoFrame};
use ct_model::Time;
use std::path::Path;

pub struct ThumbnailDecoder {
    decoder: VideoDecoder,
    rotation: i32,
}

impl ThumbnailDecoder {
    /// `maximum` is measured after display rotation. Decoding belongs on a worker.
    pub fn open(path: &Path, stream: usize, rotation: i32, maximum: [u32; 2]) -> Result<Self> {
        let rotation = quarter_turn(rotation);
        let mut decoder = VideoDecoder::open(path, Some(stream))?;
        decoder.set_max_output_size(Some(coded_bounds(rotation, maximum)));
        Ok(Self { decoder, rotation })
    }

    /// Returns the actual frame displayed at this source time, including held last
    /// frames. Seeking backwards reuses the same stream and output size.
    pub fn frame_at(&mut self, at: Time) -> Result<VideoFrame> {
        let frame = self.decoder.frame_at(at.max(Time::ZERO))?.ok_or_else(|| {
            MediaError::Unsupported("thumbnail stream contains no decoded frames".into())
        })?;
        Ok(rotate(frame, self.rotation))
    }
}

/// A display rotation snapped to the quarter turns pictures are shown at.
pub(crate) fn quarter_turn(rotation: i32) -> i32 {
    match rotation.rem_euclid(360) {
        90 => 90,
        180 => 180,
        270 => 270,
        _ => 0,
    }
}

/// Bounds for the coded frame so that it fits `maximum` once displayed upright.
pub(crate) fn coded_bounds(rotation: i32, maximum: [u32; 2]) -> (u32, u32) {
    let [w, h] = maximum.map(|value| value.max(1));
    if rotation % 180 == 90 { (h, w) } else { (w, h) }
}

pub(crate) fn rotate(frame: VideoFrame, angle: i32) -> VideoFrame {
    if angle == 0 {
        return frame;
    }
    let (width, height) = if angle == 180 {
        (frame.width, frame.height)
    } else {
        (frame.height, frame.width)
    };
    let mut rgba = vec![0; frame.rgba.len()];
    for y in 0..height {
        for x in 0..width {
            let (sx, sy) = match angle {
                90 => (y, frame.height - 1 - x),
                180 => (frame.width - 1 - x, frame.height - 1 - y),
                _ => (frame.width - 1 - y, x),
            };
            let source = ((sy * frame.width + sx) * 4) as usize;
            let target = ((y * width + x) * 4) as usize;
            rgba[target..target + 4].copy_from_slice(&frame.rgba[source..source + 4]);
        }
    }
    VideoFrame {
        pts: frame.pts,
        width,
        height,
        rgba,
    }
}

#[cfg(test)]
mod tests;
