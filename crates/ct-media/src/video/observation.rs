//! Opt-in evidence for indexed proxies; ordinary playback remains tolerant.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum VideoObservationError {
    #[error("invalid video time base or dimensions")]
    Header,
    #[error("video frame has no reported timestamp")]
    MissingTimestamp,
    #[error("reported and best-effort video timestamps disagree")]
    ConflictingTimestamp,
    #[error("video timestamp is out of range")]
    TimestampRange,
    #[error("video timestamps are not strictly increasing")]
    TimestampOrder,
    #[error("video dimensions changed")]
    Dimensions,
    #[error("alpha-capable source video is outside the proxy profile")]
    Alpha,
    #[error("video demuxer reported damaged input")]
    Demux,
    #[error("video packet is corrupt or cannot be decoded")]
    Packet,
    #[error("video frame has corruption or decode errors")]
    Frame,
}

pub(super) struct Observation {
    size: (u32, u32),
    opaque_source: bool,
    opaque_pixels: bool,
    previous: Option<Time>,
}

impl Observation {
    pub(super) fn new(size: (u32, u32), tb: ffmpeg::Rational, opaque_source: bool) -> Result<Self> {
        if size.0 == 0
            || size.1 == 0
            || u64::from(size.0) * u64::from(size.1) > 64 * 1024 * 1024
            || tb.numerator() <= 0
            || tb.denominator() <= 0
        {
            return Err(VideoObservationError::Header.into());
        }
        Ok(Self {
            size,
            opaque_source,
            opaque_pixels: false,
            previous: None,
        })
    }

    pub(super) fn require_opaque_pixels(&mut self) {
        self.opaque_pixels = true;
    }

    pub(super) fn reset_seek(&mut self) {
        self.previous = None;
    }

    pub(super) fn frame(
        &mut self,
        decoded: &frame::Video,
        tb: ffmpeg::Rational,
        start: i64,
    ) -> Result<Time> {
        // SAFETY: decoded owns a live AVFrame. Preserve unknown/future error bits
        // rather than truncating them through the wrapper's known-bit enum.
        if decoded.is_corrupt() || unsafe { (*decoded.as_ptr()).decode_error_flags != 0 } {
            return Err(VideoObservationError::Frame.into());
        }
        if (decoded.width(), decoded.height()) != self.size {
            return Err(VideoObservationError::Dimensions.into());
        }
        if (self.opaque_source && has_alpha(decoded.format()))
            || (self.opaque_pixels && !opaque_pixels(decoded))
        {
            return Err(VideoObservationError::Alpha.into());
        }
        let reported = decoded
            .pts()
            .filter(|time| is_valid_ts(*time))
            .ok_or(VideoObservationError::MissingTimestamp)?;
        if decoded
            .timestamp()
            .filter(|time| is_valid_ts(*time))
            .is_some_and(|time| time != reported)
        {
            return Err(VideoObservationError::ConflictingTimestamp.into());
        }
        let numerator = (i128::from(reported) - i128::from(start))
            * i128::from(tb.numerator())
            * i128::from(ct_model::time::TICKS_PER_SECOND);
        let denominator = i128::from(tb.denominator());
        let rounded = if numerator >= 0 {
            (numerator + denominator / 2) / denominator
        } else {
            -((-numerator + denominator / 2) / denominator)
        };
        let time = Time(i64::try_from(rounded).map_err(|_| VideoObservationError::TimestampRange)?);
        if self.previous.is_some_and(|previous| previous >= time) {
            return Err(VideoObservationError::TimestampOrder.into());
        }
        self.previous = Some(time);
        Ok(time)
    }
}

// FFV1 proxy storage uses BGRA/RGBA. Check only visible pixels, respecting stride,
// without allocating or scaling. Unexpected alpha formats are outside this private
// profile; non-alpha formats remain valid. Ordinary playback never enables this.
fn opaque_pixels(decoded: &frame::Video) -> bool {
    if !has_alpha(decoded.format()) {
        return true;
    }
    if !matches!(decoded.format(), Pixel::BGRA | Pixel::RGBA) {
        return false;
    }
    let Some(row_bytes) = (decoded.width() as usize).checked_mul(4) else {
        return false;
    };
    let stride = decoded.stride(0);
    let height = decoded.height() as usize;
    if row_bytes == 0 || height == 0 || stride < row_bytes {
        return false;
    }
    let Some(end) = stride
        .checked_mul(height - 1)
        .and_then(|at| at.checked_add(row_bytes))
    else {
        return false;
    };
    let data = decoded.data(0);
    if end > data.len() {
        return false;
    }
    (0..height).all(|y| {
        data[y * stride..y * stride + row_bytes]
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[3] == 255)
    })
}
