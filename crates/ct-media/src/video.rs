//! Video decoding with frame-accurate seeking and RGBA output.

use std::path::Path;

use ct_model::Time;
use ffmpeg_next as ffmpeg;
use ffmpeg_next::format::Pixel;
use ffmpeg_next::media::Type;
use ffmpeg_next::software::scaling;
use ffmpeg_next::util::frame;

use crate::error::{MediaError, Result};
use crate::timebase::{is_valid_ts, seek_stream, start_ts, ts_to_time};

/// A decoded frame converted to tightly packed RGBA: straight alpha, or premultiplied
/// when the decoder was asked for it ([`VideoDecoder::set_premultiplied`]).
#[derive(Clone)]
pub struct VideoFrame {
    /// Presentation time relative to the start of the stream.
    pub pts: Time,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl std::fmt::Debug for VideoFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VideoFrame")
            .field("pts", &self.pts)
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

impl VideoFrame {
    /// RGBA value of one pixel.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ]
    }
}

/// Result of [`VideoDecoder::frame_at_or_same`].
#[derive(Debug)]
pub enum FrameAt {
    /// A frame other than the one the caller shows.
    New(VideoFrame),
    /// The frame the caller shows is still the right one (it was not converted again).
    Same,
}

/// Which frames the decoder decodes ([`VideoDecoder::set_skip`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// Every frame.
    None,
    /// Keyframes only: a fast-forward look when decoding every frame is too slow.
    NonKey,
}

mod observation;
pub use observation::VideoObservationError;

/// Transparent pictures are converted at their own size (premultiplied before
/// scaling, see [`VideoDecoder::set_premultiplied`]) up to this many pixels; 8K UHD
/// fits. Larger ones (100-200 MP photos, panoramas, highly compressible "picture
/// bombs") are first scaled with straight alpha into this budget. Otherwise every
/// premultiplying decoder (preview, stills, export) would hold two full-size RGBA
/// copies of such a picture at once. Nothing is refused: projects keep rendering
/// every picture FFmpeg itself can decode.
const MAX_PREMULTIPLY_PIXELS: u64 = 32 << 20;

/// The size a transparent picture is converted at before premultiplying: its own
/// size within [`MAX_PREMULTIPLY_PIXELS`], never smaller than the output size.
fn premultiply_size((w, h): (u32, u32), (ow, oh): (u32, u32)) -> (u32, u32) {
    let pixels = u64::from(w) * u64::from(h);
    if pixels <= MAX_PREMULTIPLY_PIXELS {
        return (w, h);
    }
    let scale = (MAX_PREMULTIPLY_PIXELS as f64 / pixels as f64).sqrt();
    (
        ((f64::from(w) * scale).floor() as u32).clamp(ow.min(w), w),
        ((f64::from(h) * scale).floor() as u32).clamp(oh.min(h), h),
    )
}

struct RawFrame {
    frame: frame::Video,
    pts: Time,
}

struct Scaler {
    context: scaling::Context,
    key: (Pixel, u32, u32, u32, u32),
}

pub struct VideoDecoder {
    observation: Option<observation::Observation>,
    #[cfg(test)]
    test_fault: Option<observation_tests::Fault>,
    input: ffmpeg::format::context::Input,
    stream_index: usize,
    time_base: ffmpeg::Rational,
    start_ts: i64,
    /// Half a time-base unit: containers round timestamps (MKV to 1 ms), so a frame may
    /// carry a timestamp slightly after its ideal start.
    tolerance: Time,
    decoder: ffmpeg::decoder::Video,
    scaler: Option<Scaler>,
    max_size: Option<(u32, u32)>,
    premultiplied: bool,
    pending: Option<RawFrame>,
    eof_sent: bool,
    /// The decoder returned its last frame since the last seek.
    drained: bool,
    /// The last frame handed out; reused when the requested time still falls into it
    /// and used to decide whether a seek is needed.
    current: Option<RawFrame>,
    skip: Skip,
    conversions: u64,
}

impl VideoDecoder {
    /// Opens the given video stream, or the best one when `stream_index` is `None`.
    pub fn open(path: &Path, stream_index: Option<usize>) -> Result<Self> {
        Self::open_inner(path, stream_index, None)
    }

    pub(crate) fn open_observed(
        path: &Path,
        stream_index: Option<usize>,
        opaque_source: bool,
    ) -> Result<Self> {
        Self::open_inner(path, stream_index, Some(opaque_source))
    }

    /// Private proxy constraint checked on native frames before conversion.
    pub(crate) fn require_opaque_pixels(&mut self) {
        if let Some(observation) = &mut self.observation {
            observation.require_opaque_pixels();
        }
    }

    fn open_inner(
        path: &Path,
        stream_index: Option<usize>,
        observed: Option<bool>,
    ) -> Result<Self> {
        crate::init();
        let input = crate::restricted_input::open(path).map_err(|source| MediaError::Open {
            path: path.to_owned(),
            source,
        })?;
        let stream = match stream_index {
            Some(i) => input
                .stream(i)
                .filter(|s| s.parameters().medium() == Type::Video)
                .ok_or(MediaError::BadStream(i))?,
            None => input
                .streams()
                .best(Type::Video)
                .ok_or(MediaError::NoStream("video"))?,
        };
        let stream_index = stream.index();
        let time_base = stream.time_base();
        let start_ts = start_ts(stream.start_time());
        let mut context = ffmpeg::codec::context::Context::from_parameters(stream.parameters())?;
        context.set_threading(ffmpeg::threading::Config {
            kind: ffmpeg::threading::Type::Frame,
            count: 0,
        });
        let decoder = context.decoder().video()?;
        let observation = observed
            .map(|opaque| {
                observation::Observation::new(
                    (decoder.width(), decoder.height()),
                    time_base,
                    opaque,
                )
            })
            .transpose()?;
        Ok(Self {
            observation,
            #[cfg(test)]
            test_fault: None,
            input,
            stream_index,
            time_base,
            start_ts,
            tolerance: Time::from_rational(
                1,
                time_base.numerator() as i64,
                2 * time_base.denominator() as i64,
            ) + Time(1),
            decoder,
            scaler: None,
            max_size: None,
            premultiplied: false,
            pending: None,
            eof_sent: false,
            drained: false,
            current: None,
            skip: Skip::None,
            conversions: 0,
        })
    }

    pub(crate) fn source_tolerance(&self) -> Time {
        self.tolerance
    }

    pub fn stream_index(&self) -> usize {
        self.stream_index
    }

    /// Coded size of the stream.
    pub fn source_size(&self) -> (u32, u32) {
        (self.decoder.width(), self.decoder.height())
    }

    /// Limits the output size; frames are scaled down to fit, keeping the aspect ratio.
    /// `None` outputs frames at their native size.
    pub fn set_max_output_size(&mut self, max: Option<(u32, u32)>) {
        self.max_size = max.map(|(w, h)| (w.max(1), h.max(1)));
    }

    /// Outputs premultiplied alpha. Frames with transparency are then converted at
    /// their own size and scaled down after premultiplying, so that soft edges keep
    /// their color (opaque frames are the same either way).
    pub fn set_premultiplied(&mut self, premultiplied: bool) {
        self.premultiplied = premultiplied;
    }

    /// Decodes every frame or keyframes only. Takes effect at the next seek (frames
    /// decoded after skipped ones would be broken); `frame_at` seeks on its next call.
    pub fn set_skip(&mut self, skip: Skip) {
        if skip == self.skip {
            return;
        }
        self.skip = skip;
        self.decoder.skip_frame(match skip {
            Skip::None => ffmpeg::Discard::Default,
            Skip::NonKey => ffmpeg::Discard::NonKey,
        });
        self.current = None;
        self.pending = None;
    }

    pub fn skip(&self) -> Skip {
        self.skip
    }

    /// Number of frames converted to RGBA so far (diagnostics: shows reuse).
    pub fn conversions(&self) -> u64 {
        self.conversions
    }

    /// Whether every frame of the stream has been decoded since the last seek: later
    /// times all show the last frame.
    pub fn is_exhausted(&self) -> bool {
        self.drained && self.pending.is_none()
    }

    /// Some streams announce their dimensions only in their first picture.
    /// Probing needs that picture's native format, without an RGBA conversion.
    pub(crate) fn first_picture_format(
        path: &Path,
        stream: usize,
    ) -> Result<Option<(u32, u32, Pixel)>> {
        let mut decoder = Self::open(path, Some(stream))?;
        Ok(decoder
            .next_raw()?
            .map(|raw| (raw.frame.width(), raw.frame.height(), raw.frame.format())))
    }

    /// Positions the decoder so that the next frames start at or before `t`
    /// (the preceding keyframe).
    pub fn seek(&mut self, t: Time) -> Result<()> {
        seek_stream(
            &mut self.input,
            self.stream_index,
            self.time_base,
            self.start_ts,
            t,
        )?;
        self.decoder.flush();
        self.pending = None;
        self.eof_sent = false;
        self.drained = false;
        self.current = None;
        if let Some(observation) = &mut self.observation {
            observation.reset_seek();
        }
        Ok(())
    }

    /// Next frame in presentation order, or `None` at the end of the stream.
    pub fn next_frame(&mut self) -> Result<Option<VideoFrame>> {
        self.next_observed_frame(&|| false)
    }

    pub(crate) fn next_observed_frame(
        &mut self,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Option<VideoFrame>> {
        if cancel() {
            return Err(MediaError::Cancelled);
        }
        let raw = match self.pending.take() {
            Some(raw) => Some(raw),
            None => self.next_raw_interruptible(cancel)?,
        };
        match raw {
            Some(raw) => self.present(raw).map(Some),
            None => Ok(None),
        }
    }

    /// The frame that is displayed at time `t`: the last frame whose timestamp is not
    /// after `t`. Seeks only when `t` is not shortly ahead of the current position.
    pub fn frame_at(&mut self, t: Time) -> Result<Option<VideoFrame>> {
        Ok(match self.frame_at_or_same(t, None)? {
            Some(FrameAt::New(frame)) => Some(frame),
            Some(FrameAt::Same) | None => None,
        })
    }

    /// Like [`Self::frame_at`], but returns [`FrameAt::Same`] without converting when
    /// the frame displayed at `t` is the one with timestamp `shown` (the caller's
    /// picture). `None` when the stream has no frame.
    pub fn frame_at_or_same(&mut self, t: Time, shown: Option<Time>) -> Result<Option<FrameAt>> {
        let sequential = self.current.as_ref().is_some_and(|c| {
            c.pts <= t
                && (t - c.pts < Time::from_seconds(1.0)
                    // The next frame is known to come after `t`.
                    || self
                        .pending
                        .as_ref()
                        .is_some_and(|p| p.pts > t + self.tolerance))
        });
        let mut best: Option<RawFrame> = if sequential {
            self.current.take()
        } else {
            self.seek(t)?;
            None
        };
        loop {
            let raw = match self.pending.take() {
                Some(raw) => raw,
                None => match self.next_raw()? {
                    Some(raw) => raw,
                    None => break,
                },
            };
            if raw.pts <= t + self.tolerance {
                best = Some(raw);
                if self.skip == Skip::NonKey && !sequential {
                    // A seek lands on the last keyframe before `t`: no need to decode
                    // the next one (each can take long) to know it comes later.
                    break;
                }
                continue;
            }
            if best.is_none() {
                // Stream starts after `t` (e.g. leading B-frames trimmed): show the first frame.
                best = Some(raw);
            } else {
                self.pending = Some(raw);
            }
            break;
        }
        let Some(raw) = best else {
            return Ok(None);
        };
        if shown == Some(raw.pts) {
            self.current = Some(raw);
            return Ok(Some(FrameAt::Same));
        }
        self.present(raw).map(|frame| Some(FrameAt::New(frame)))
    }

    /// Converts `raw` and remembers it as the current frame.
    fn present(&mut self, raw: RawFrame) -> Result<VideoFrame> {
        let frame = self.convert(&raw);
        self.current = Some(raw);
        frame
    }

    fn next_raw(&mut self) -> Result<Option<RawFrame>> {
        self.next_raw_interruptible(&|| false)
    }

    fn next_raw_interruptible(&mut self, cancel: &dyn Fn() -> bool) -> Result<Option<RawFrame>> {
        loop {
            if cancel() {
                return Err(MediaError::Cancelled);
            }
            let mut decoded = frame::Video::empty();
            match self.decoder.receive_frame(&mut decoded) {
                Ok(()) => {
                    #[cfg(test)]
                    self.test_frame_fault(&mut decoded);
                    let observed = self
                        .observation
                        .as_mut()
                        .map(|state| state.frame(&decoded, self.time_base, self.start_ts))
                        .transpose()?;
                    let ts = decoded
                        .timestamp()
                        .or_else(|| decoded.pts())
                        .filter(|t| is_valid_ts(*t));
                    let pts = match observed {
                        Some(pts) => pts,
                        None => ts.map_or(Time::ZERO, |ts| {
                            ts_to_time(ts - self.start_ts, self.time_base)
                        }),
                    };
                    return Ok(Some(RawFrame {
                        frame: decoded,
                        pts,
                    }));
                }
                Err(ffmpeg::Error::Eof) => {
                    self.drained = true;
                    return Ok(None);
                }
                Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::util::error::EAGAIN => {}
                Err(err) => return Err(err.into()),
            }
            if self.eof_sent {
                self.drained = true;
                return Ok(None);
            }
            if self.observation.is_some() {
                self.feed_observed(cancel)?;
            } else {
                self.feed()?;
            }
        }
    }

    /// Sends the next packet of our stream to the decoder, or EOF.
    fn feed(&mut self) -> Result<()> {
        let index = self.stream_index;
        for (stream, packet) in self.input.packets() {
            if stream.index() != index {
                continue;
            }
            match self.decoder.send_packet(&packet) {
                Ok(()) => return Ok(()),
                // Corrupt packets are skipped like players do.
                Err(ffmpeg::Error::InvalidData) => {
                    log::debug!("skipping corrupt video packet");
                    continue;
                }
                Err(err) => return Err(err.into()),
            }
        }
        self.decoder.send_eof()?;
        self.eof_sent = true;
        Ok(())
    }

    fn feed_observed(&mut self, cancel: &dyn Fn() -> bool) -> Result<()> {
        loop {
            if cancel() {
                return Err(MediaError::Cancelled);
            }
            let mut packet = ffmpeg::Packet::empty();
            let read = packet.read(&mut self.input);
            #[cfg(test)]
            let read = self.test_read_fault(read);
            match read {
                Ok(()) => {}
                Err(ffmpeg::Error::Eof) => {
                    self.decoder.send_eof()?;
                    self.eof_sent = true;
                    return Ok(());
                }
                Err(ffmpeg::Error::InvalidData) => return Err(VideoObservationError::Demux.into()),
                Err(error) => return Err(error.into()),
            }
            if packet.stream() != self.stream_index {
                continue;
            }
            #[cfg(test)]
            self.test_packet_fault(&mut packet);
            if packet.is_corrupt() {
                return Err(VideoObservationError::Packet.into());
            }
            let sent = self.decoder.send_packet(&packet);
            #[cfg(test)]
            let sent = self.test_send_fault(sent);
            match sent {
                Ok(()) => return Ok(()),
                Err(ffmpeg::Error::InvalidData) => return Err(VideoObservationError::Packet.into()),
                Err(error) => return Err(error.into()),
            }
        }
    }

    fn output_size(&self, w: u32, h: u32) -> (u32, u32) {
        match self.max_size {
            Some((mw, mh)) if w > mw || h > mh => {
                let scale = (mw as f64 / w as f64).min(mh as f64 / h as f64);
                (
                    ((w as f64 * scale).round() as u32).max(1),
                    ((h as f64 * scale).round() as u32).max(1),
                )
            }
            _ => (w, h),
        }
    }

    fn convert(&mut self, raw: &RawFrame) -> Result<VideoFrame> {
        self.conversions += 1;
        let (w, h) = (raw.frame.width(), raw.frame.height());
        let (ow, oh) = self.output_size(w, h);
        // FFmpeg scales straight alpha: transparent pictures are scaled here, after
        // premultiplying (huge ones only from a bounded intermediate size).
        let premultiply = self.premultiplied && has_alpha(raw.frame.format());
        let (sw, sh) = if premultiply {
            premultiply_size((w, h), (ow, oh))
        } else {
            (ow, oh)
        };
        let key = (raw.frame.format(), w, h, sw, sh);
        if self.scaler.as_ref().is_none_or(|s| s.key != key) {
            let mut context =
                scaling::Context::get(key.0, w, h, Pixel::RGBA, sw, sh, scaling::Flags::BILINEAR)?;
            apply_colorspace(&mut context, &raw.frame);
            self.scaler = Some(Scaler { context, key });
        }
        let scaler = self.scaler.as_mut().expect("scaler was just created");
        let mut out = frame::Video::empty();
        scaler.context.run(&raw.frame, &mut out)?;
        let stride = out.stride(0);
        let row = sw as usize * 4;
        let data = out.data(0);
        let mut rgba = Vec::with_capacity(row * sh as usize);
        for y in 0..sh as usize {
            rgba.extend_from_slice(&data[y * stride..y * stride + row]);
        }
        if premultiply {
            crate::alpha::premultiply(&mut rgba);
            if (sw, sh) != (ow, oh) {
                rgba = crate::alpha::scale_premultiplied(&rgba, [sw, sh], [ow, oh]);
            }
        }
        Ok(VideoFrame {
            pts: raw.pts,
            width: ow,
            height: oh,
            rgba,
        })
    }
}

/// Whether frames in `format` carry transparency (RGBA, YUVA, palettes, ...).
fn has_alpha(format: Pixel) -> bool {
    format.descriptor().is_some_and(|descriptor| {
        // SAFETY: descriptors point into FFmpeg's static table of pixel formats.
        let flags = unsafe { (*descriptor.as_ptr()).flags };
        flags & ffmpeg::ffi::AV_PIX_FMT_FLAG_ALPHA as u64 != 0
    })
}

/// Uses the frame's color matrix and range for the YUV→RGB conversion (swscale
/// defaults to BT.601 limited range, which shifts colors of HD material).
fn apply_colorspace(context: &mut scaling::Context, frame: &frame::Video) {
    use ffmpeg::ffi;
    use ffmpeg::util::color::{Range, Space};
    let space = match frame.color_space() {
        Space::BT709 => ffi::SWS_CS_ITU709,
        Space::BT2020NCL | Space::BT2020CL => ffi::SWS_CS_BT2020,
        Space::FCC => ffi::SWS_CS_FCC,
        Space::SMPTE240M => ffi::SWS_CS_SMPTE240M,
        Space::Unspecified if frame.height() >= 720 || crate::colour::bt709() => ffi::SWS_CS_ITU709,
        _ => ffi::SWS_CS_ITU601,
    };
    let src_full = matches!(frame.color_range(), Range::JPEG) as i32;
    // SAFETY: the context pointer is valid for the lifetime of `context`;
    // sws_getCoefficients returns pointers to static tables.
    unsafe {
        ffi::sws_setColorspaceDetails(
            context.as_mut_ptr(),
            ffi::sws_getCoefficients(space),
            src_full,
            ffi::sws_getCoefficients(ffi::SWS_CS_DEFAULT),
            1,
            0,
            1 << 16,
            1 << 16,
        );
    }
}

#[cfg(test)]
mod observation_tests;

#[cfg(test)]
mod premultiply_size_tests {
    use super::*;

    #[test]
    fn huge_transparent_pictures_convert_within_the_budget() {
        // Up to the budget, transparent pictures keep their own size.
        assert_eq!(premultiply_size((7680, 4320), (1920, 1080)), (7680, 4320));
        // A 200 MP photo with alpha: bounded, aspect kept, never below the output.
        let (sw, sh) = premultiply_size((16320, 12240), (1920, 1440));
        assert!(u64::from(sw) * u64::from(sh) <= MAX_PREMULTIPLY_PIXELS);
        assert!(sw >= 1920 && sh >= 1440, "{sw}x{sh}");
        assert!((f64::from(sw) / f64::from(sh) - 16320.0 / 12240.0).abs() < 0.01);
        // An output larger than the budget is converted at the output size.
        assert_eq!(premultiply_size((16000, 16000), (8192, 8192)), (8192, 8192));
    }
}
