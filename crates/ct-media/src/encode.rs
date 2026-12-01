//! Encoding and muxing: RGBA frames and interleaved `f32` audio into any container
//! and codec FFmpeg supports.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::OnceLock;

use ct_model::{FrameRate, Time};
use ffmpeg_next as ffmpeg;
use ffmpeg_next::format::Pixel;
use ffmpeg_next::format::Sample;
use ffmpeg_next::format::sample::Type as SampleType;
use ffmpeg_next::software::{resampling, scaling};
use ffmpeg_next::util::channel_layout::ChannelLayout;
use ffmpeg_next::util::frame;
use ffmpeg_next::{Dictionary, Rational, codec, encoder};

use crate::error::{MediaError, Result};

mod input;
mod mp4_chapter_clock;

/// How the video encoder spends bits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RateControl {
    /// Constant quality on the encoder's own scale (CRF/CQ/QP, lower = better).
    Quality(u32),
    /// Average bit rate in bits per second, optionally capped.
    Bitrate { average: u64, max: Option<u64> },
    /// A constant-rate VBV target and its buffer size, both in bits.
    Cbr { bitrate: u64, buffer: u64 },
    /// Average target, peak ceiling and VBV buffer, all in bits.
    Vbr { average: u64, max: u64, buffer: u64 },
}

impl RateControl {
    pub fn validate(self) -> Result<()> {
        let valid = |rate: u64| rate > 0 && rate <= i32::MAX as u64;
        let okay = match self {
            Self::Quality(q) => q <= 63,
            Self::Bitrate { average, max } => {
                valid(average) && max.is_none_or(|max| valid(max) && max >= average)
            }
            Self::Cbr { bitrate, buffer } => valid(bitrate) && valid(buffer),
            Self::Vbr {
                average,
                max,
                buffer,
            } => valid(average) && valid(max) && max >= average && valid(buffer),
        };
        if okay {
            Ok(())
        } else {
            Err(MediaError::Unsupported(
                "invalid rate-control values".into(),
            ))
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoSettings {
    /// FFmpeg encoder name, e.g. `libx264`, `hevc_nvenc`, `prores_ks`.
    pub encoder: String,
    pub width: u32,
    pub height: u32,
    pub frame_rate: FrameRate,
    pub rate: RateControl,
    /// Distance between keyframes in frames (`None`: encoder default).
    pub keyframe_interval: Option<u32>,
    /// Encoder speed/efficiency preset (encoder-specific names).
    pub preset: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioSettings {
    /// FFmpeg encoder name, e.g. `aac`, `libopus`, `libmp3lame`, `flac`, `pcm_s16le`.
    pub encoder: String,
    /// Rate of the samples written. The stream is encoded at this rate when the
    /// encoder accepts it, otherwise resampled to a rate it does (48 kHz preferred),
    /// e.g. a 192 kHz device for AAC, whose maximum is 96 kHz.
    pub sample_rate: u32,
    pub channels: u16,
    pub bitrate: Option<u64>,
}

/// A chapter mark written to containers that support chapters (MP4, MKV).
#[derive(Debug, Clone, PartialEq)]
pub struct Chapter {
    pub start: Time,
    pub end: Time,
    pub title: String,
}

struct Mp4ChapterClock {
    starts: Vec<u32>,
    end: u32,
    file: File,
}

impl Mp4ChapterClock {
    /// The clock repair, when these chapters need it. The caller reserves the room
    /// for it in the file's metadata (`mp4_chapter_clock::RESERVE`).
    fn prepare(
        path: &Path,
        output: &ffmpeg::format::context::Output,
        chapters: &[Chapter],
    ) -> Result<Option<Self>> {
        let Some(first) = chapters.first() else {
            return Ok(None);
        };
        if output.format().name() != "mp4" || first.start.as_millis() <= 0 {
            return Ok(None);
        }
        let mut starts = Vec::with_capacity(chapters.len());
        let mut previous_end = first.start.as_millis();
        for chapter in chapters {
            let start = chapter.start.as_millis();
            let end = chapter.end.as_millis();
            // FFmpeg's ordinary millisecond chapter API remains available for
            // noncontiguous or version-1 track clocks.
            if start != previous_end
                || end <= start
                || end >= i64::from(i32::MAX)
                || chapter.title.is_empty()
            {
                return Ok(None);
            }
            starts.push(start as u32);
            previous_end = end;
        }
        let mut open = OpenOptions::new();
        open.read(true).write(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // Permit FFmpeg's faststart reader; pin the output against renames.
            open.share_mode(0x00000001 | 0x00000002); // FILE_SHARE_READ | FILE_SHARE_WRITE
        }
        let file = open.open(path)?;
        Ok(Some(Self {
            starts,
            end: previous_end as u32,
            file,
        }))
    }
}

struct VideoOut {
    progress: crate::RecordingStreamProgress,
    encoder: encoder::Video,
    // Declared after the encoder so its borrowed stats buffer is dropped last.
    stats: crate::encode_pass::Stats,
    stream: usize,
    scaler: scaling::Context,
    input: frame::Video,
    output: frame::Video,
    time_base: Rational,
    index: i64,
}

struct AudioOut {
    progress: crate::RecordingStreamProgress,
    encoder: encoder::Audio,
    stream: usize,
    /// Converts written samples to the encoder's rate when it cannot take theirs.
    rate_converter: Option<RateConverter>,
    resampler: resampling::Context,
    /// Samples per channel per encoder frame (0: any size).
    frame_size: usize,
    /// Some fixed-block codecs (notably FLAC) accept an exact short final frame.
    small_last_frame: bool,
    channels: usize,
    pending: Vec<f32>,
    /// Next presentation time in samples.
    pts: i64,
    /// The encoder's rate: of `pending`, the frames and their timestamps.
    rate: u32,
}

/// Interleaved `f32` sample-rate conversion in front of a fixed-rate encoder.
struct RateConverter {
    context: resampling::Context,
    layout: ChannelLayout,
    channels: usize,
    input_rate: u32,
    output_rate: u32,
}

impl RateConverter {
    fn new(channels: usize, input_rate: u32, output_rate: u32) -> Result<Self> {
        let layout = ChannelLayout::default(channels as i32);
        let packed = Sample::F32(SampleType::Packed);
        Ok(Self {
            context: resampling::Context::get(
                packed,
                layout,
                input_rate,
                packed,
                layout,
                output_rate,
            )?,
            layout,
            channels,
            input_rate,
            output_rate,
        })
    }

    /// Output frames the next conversion can produce, with room for the filter delay.
    fn capacity(&self, input_frames: usize) -> usize {
        let scaled =
            input_frames as u64 * u64::from(self.output_rate) / u64::from(self.input_rate.max(1));
        scaled as usize + 256
    }

    /// Appends the converted `samples` to `out`; the converter keeps its filter delay.
    fn convert(&mut self, samples: &[f32], out: &mut Vec<f32>) -> Result<()> {
        let frames = samples.len() / self.channels;
        if frames == 0 {
            return Ok(());
        }
        let mut input = frame::Audio::new(Sample::F32(SampleType::Packed), frames, self.layout);
        input.set_rate(self.input_rate);
        {
            let bytes = input.data_mut(0);
            for (i, s) in samples[..frames * self.channels].iter().enumerate() {
                bytes[i * 4..i * 4 + 4].copy_from_slice(&s.to_ne_bytes());
            }
        }
        let mut output = frame::Audio::new(
            Sample::F32(SampleType::Packed),
            self.capacity(frames),
            self.layout,
        );
        self.context.run(&input, &mut output)?;
        Self::append(&output, self.channels, out);
        Ok(())
    }

    /// Appends the samples still held in the filter delay, at the end of the stream.
    fn flush(&mut self, out: &mut Vec<f32>) -> Result<()> {
        loop {
            let mut output = frame::Audio::new(
                Sample::F32(SampleType::Packed),
                self.capacity(0),
                self.layout,
            );
            self.context.flush(&mut output)?;
            if output.samples() == 0 {
                return Ok(());
            }
            Self::append(&output, self.channels, out);
        }
    }

    fn append(output: &frame::Audio, channels: usize, out: &mut Vec<f32>) {
        let values = output.samples() * channels;
        out.extend(
            output.data(0)[..values * 4]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|bytes| f32::from_ne_bytes(*bytes)),
        );
    }
}

/// The rate to encode samples written at `rate`: that rate itself when the encoder
/// accepts it, otherwise 48 kHz, or else the closest rate it accepts.
fn encoder_rate(codec: &ffmpeg::Codec, rate: u32) -> u32 {
    let supported: Vec<u32> = codec
        .audio()
        .ok()
        .and_then(|audio| audio.rates().map(|rates| rates.map(|r| r as u32).collect()))
        .unwrap_or_default();
    if supported.is_empty() || supported.contains(&rate) {
        return rate;
    }
    if supported.contains(&48_000) {
        return 48_000;
    }
    supported
        .into_iter()
        .min_by_key(|candidate| candidate.abs_diff(rate))
        .unwrap_or(rate)
}

/// Pixel formats in order of preference for the encoded stream.
const PIXEL_PREFERENCE: &[Pixel] = &[
    Pixel::YUV420P,
    Pixel::NV12,
    Pixel::YUV422P10LE,
    Pixel::YUV422P,
    Pixel::YUV444P,
    Pixel::YUVA444P10LE,
    Pixel::RGBA,
    Pixel::RGB24,
    Pixel::BGRA,
];

fn choose_pixel_format(codec: &ffmpeg::Codec) -> Pixel {
    let supported: Vec<Pixel> = codec
        .video()
        .ok()
        .and_then(|v| v.formats().map(|f| f.collect()))
        .unwrap_or_default();
    if supported.is_empty() {
        return Pixel::YUV420P;
    }
    // ProRes and DNxHR: prefer 10-bit 4:2:2 (their native editing formats).
    let name = codec.name();
    if (name.starts_with("prores") || name == "dnxhd") && supported.contains(&Pixel::YUV422P10LE) {
        return Pixel::YUV422P10LE;
    }
    PIXEL_PREFERENCE
        .iter()
        .copied()
        .find(|p| supported.contains(p))
        .unwrap_or(supported[0])
}

fn choose_sample_format(codec: &ffmpeg::Codec) -> Sample {
    let supported: Vec<Sample> = codec
        .audio()
        .ok()
        .and_then(|a| a.formats().map(|f| f.collect()))
        .unwrap_or_default();
    let preference = [
        Sample::F32(SampleType::Planar),
        Sample::F32(SampleType::Packed),
        Sample::I16(SampleType::Packed),
        Sample::I16(SampleType::Planar),
        Sample::I32(SampleType::Packed),
        Sample::I32(SampleType::Planar),
    ];
    preference
        .into_iter()
        .find(|s| supported.contains(s))
        .or_else(|| supported.first().copied())
        .unwrap_or(Sample::F32(SampleType::Planar))
}

/// Encoder options for the requested rate control.
fn rate_options(
    encoder: &str,
    rate: RateControl,
    preset: Option<&str>,
) -> (Option<usize>, Option<usize>, Dictionary<'static>) {
    let mut options = Dictionary::new();
    let family = |prefixes: &[&str]| prefixes.iter().any(|p| encoder.starts_with(p));
    let mut bitrate = None;
    let mut maxrate = None;
    match rate {
        RateControl::Quality(q) => {
            let q = q.to_string();
            if family(&["libx264", "libx265", "libsvtav1", "libaom", "librav1e"]) {
                options.set("crf", &q);
            } else if family(&["libvpx"]) {
                options.set("crf", &q);
                bitrate = Some(0);
            } else if encoder.ends_with("_nvenc") {
                options.set("rc", "vbr");
                options.set("cq", &q);
                bitrate = Some(0);
            } else if encoder.ends_with("_amf") {
                options.set("rc", "cqp");
                options.set("qp_i", &q);
                options.set("qp_p", &q);
                options.set("qp_b", &q);
            } else if encoder.ends_with("_qsv") {
                options.set("global_quality", &q);
            } else if encoder.starts_with("prores") {
                // Profile 3 = 422 HQ; quality is implied by the profile.
                options.set("profile", "3");
            } else if encoder == "dnxhd" {
                options.set("profile", "dnxhr_hqx");
            } else {
                options.set("qscale", &q);
            }
        }
        RateControl::Bitrate { average, max } => {
            bitrate = Some(average as usize);
            maxrate = max.map(|m| m as usize);
            if let Some(m) = max {
                options.set("bufsize", &(m * 2).to_string());
            }
            if encoder.ends_with("_nvenc") {
                options.set("rc", if max.is_some() { "vbr" } else { "cbr" });
            }
        }
        RateControl::Cbr {
            bitrate: average,
            buffer,
        }
        | RateControl::Vbr {
            average,
            max: _,
            buffer,
        } => {
            let (peak, constant) = match rate {
                RateControl::Cbr { bitrate, .. } => (bitrate, true),
                RateControl::Vbr { max, .. } => (max, false),
                _ => unreachable!(),
            };
            bitrate = Some(average as usize);
            maxrate = Some(peak as usize);
            options.set("bufsize", &buffer.to_string());
            if constant {
                options.set("minrate", &average.to_string());
            }
            if encoder.ends_with("_nvenc") {
                options.set("rc", if constant { "cbr" } else { "vbr" });
            } else if encoder.ends_with("_amf") {
                options.set("rc", if constant { "cbr" } else { "vbr_peak" });
            }
        }
    }
    if let Some(p) = preset {
        options.set("preset", p);
    }
    (bitrate, maxrate, options)
}

/// Pixel layout of frames passed to the writer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InputFormat {
    #[default]
    Rgba,
    /// What Windows screen capture delivers.
    Bgra,
}

/// A video stream of a multi-stream file.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoStream {
    pub settings: VideoSettings,
    pub title: Option<String>,
    pub input: InputFormat,
}

/// An audio stream of a multi-stream file.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioStream {
    pub settings: AudioSettings,
    pub title: Option<String>,
}

/// Writes one output file with any number of video and audio streams.
pub struct MediaWriter {
    output: ffmpeg::format::context::Output,
    videos: Vec<VideoOut>,
    audios: Vec<AudioOut>,
    path: PathBuf,
    recording: bool,
    chapter_clock: Option<Mp4ChapterClock>,
}

impl MediaWriter {
    /// Creates a file with at most one video and one audio stream (RGBA input).
    pub fn create(
        path: &Path,
        video: Option<&VideoSettings>,
        audio: Option<&AudioSettings>,
        chapters: &[Chapter],
    ) -> Result<Self> {
        Self::create_with_subtitles(path, video, audio, chapters, None)
    }

    pub fn create_with_subtitles(
        path: &Path,
        video: Option<&VideoSettings>,
        audio: Option<&AudioSettings>,
        chapters: &[Chapter],
        subtitles: Option<&crate::SubtitleTrack>,
    ) -> Result<Self> {
        Self::create_with_options(
            path,
            video,
            audio,
            chapters,
            subtitles,
            &crate::WriterOptions::default(),
        )
    }

    pub fn create_with_options(
        path: &Path,
        video: Option<&VideoSettings>,
        audio: Option<&AudioSettings>,
        chapters: &[Chapter],
        subtitles: Option<&crate::SubtitleTrack>,
        options: &crate::WriterOptions,
    ) -> Result<Self> {
        let videos: Vec<VideoStream> = video
            .map(|s| VideoStream {
                settings: s.clone(),
                title: None,
                input: InputFormat::Rgba,
            })
            .into_iter()
            .collect();
        let audios: Vec<AudioStream> = audio
            .map(|s| AudioStream {
                settings: s.clone(),
                title: None,
            })
            .into_iter()
            .collect();
        Self::create_multi_with_options(path, &videos, &audios, chapters, subtitles, options, false)
    }

    /// Creates a file; the container is chosen from the extension. Streams keep the
    /// given order (video streams first, then audio streams).
    pub fn create_multi(
        path: &Path,
        videos: &[VideoStream],
        audios: &[AudioStream],
        chapters: &[Chapter],
    ) -> Result<Self> {
        Self::create_multi_with_options(
            path,
            videos,
            audios,
            chapters,
            None,
            &crate::WriterOptions::default(),
            false,
        )
    }

    /// Opens one recording container with a short bounded mux buffer. Unlike export,
    /// recording disables video reordering/lookahead and permits live checkpoints.
    /// The caller owns the newly reserved working path; this function replaces it.
    pub fn create_recording(
        path: &Path,
        videos: &[VideoStream],
        audios: &[AudioStream],
    ) -> Result<Self> {
        let options = crate::WriterOptions {
            mux: Some(crate::MuxOptions {
                container: crate::Container::Matroska,
                fast_start: false,
            }),
            ..Default::default()
        };
        Self::create_multi_with_options(path, videos, audios, &[], None, &options, true)
    }

    fn create_multi_with_options(
        path: &Path,
        videos: &[VideoStream],
        audios: &[AudioStream],
        chapters: &[Chapter],
        subtitles: Option<&crate::SubtitleTrack>,
        options: &crate::WriterOptions,
        recording: bool,
    ) -> Result<Self> {
        // FFmpeg's chapter media clock follows this option and can exceed its
        // chapter packet-duration bounds. Custom-clock B1 outputs keep exact
        // chapters in their manifest, with ordinary AV tracks only. The existing
        // default millisecond chapter path remains unchanged.
        if options.movie_timescale.is_some_and(|scale| scale != 1000) && !chapters.is_empty() {
            return Err(MediaError::Unsupported(
                "custom movie timescale with embedded chapters is unsupported".into(),
            ));
        }
        if let Some(scale) = options.movie_timescale
            && (scale == 0
                || scale > i32::MAX as u32
                || !options.mux.is_some_and(|mux| {
                    matches!(mux.container, crate::Container::Mp4 | crate::Container::Mov)
                }))
        {
            return Err(MediaError::Unsupported("movie clock requires an explicit MP4/MOV muxer and a positive signed-32-bit timescale".into()));
        }
        if let Some(mux) = options.mux {
            mux.validate()?;
        }
        for video in videos {
            video.settings.rate.validate()?;
            if options.mux.is_some()
                && (video.settings.width == 0
                    || video.settings.height == 0
                    || (!options.preserve_alpha
                        && (video.settings.width % 2 != 0 || video.settings.height % 2 != 0)))
            {
                return Err(MediaError::Unsupported(
                    "video dimensions must be positive and even".into(),
                ));
            }
        }
        crate::init();
        let output = if matches!(options.pass, crate::EncoderPass::First(_)) {
            ffmpeg::format::output_as(path, "null")
        } else if let Some(mux) = options.mux {
            ffmpeg::format::output_as(path, mux.container.format_name())
        } else {
            ffmpeg::format::output(path)
        };
        let mut output = output.map_err(|source| MediaError::Open {
            path: path.to_owned(),
            source,
        })?;
        let global_header = output
            .format()
            .flags()
            .contains(ffmpeg::format::Flags::GLOBAL_HEADER);
        let mut video_outs = Vec::new();
        for v in videos {
            video_outs.push(Self::add_video(
                &mut output,
                v,
                global_header,
                options,
                recording,
            )?);
        }
        let mut audio_outs = Vec::new();
        for a in audios {
            audio_outs.push(Self::add_audio(&mut output, a, global_header)?);
        }
        for (i, chapter) in chapters.iter().enumerate() {
            output.add_chapter(
                i as i64,
                Rational::new(1, 1000),
                chapter.start.as_millis(),
                chapter.end.as_millis(),
                &chapter.title,
            )?;
        }
        let chapter_clock = Mp4ChapterClock::prepare(path, &output, chapters)?;
        // The file's metadata, and the room the chapter clock repair takes back.
        // FFmpeg writes that exact private item inside moov; consuming its space
        // keeps all chunk offsets unchanged, including with faststart. Without
        // other metadata it is the comment of the file. With other metadata an
        // MP4 or MOV is written with free-form keys, the comment is the file's
        // own, and the room is reserved under a key of its own.
        let first_pass = matches!(options.pass, crate::EncoderPass::First(_));
        let tagged = !options.metadata.is_empty() && !first_pass;
        let free_form = tagged && matches!(output.format().name(), "mp4" | "mov");
        if tagged || chapter_clock.is_some() {
            let mut metadata = Dictionary::new();
            if tagged {
                for (key, value) in &options.metadata {
                    metadata.set(key, value);
                }
            }
            if chapter_clock.is_some() {
                let key = if free_form {
                    mp4_chapter_clock::RESERVE_KEY
                } else {
                    "comment"
                };
                metadata.set(key, mp4_chapter_clock::RESERVE);
            }
            output.set_metadata(metadata);
        }
        let subtitle_stream = subtitles
            .map(|track| crate::subtitles::add_stream(&mut output, track))
            .transpose()?;
        let mut header = Dictionary::new();
        if let Some(scale) = options.movie_timescale {
            header.set("movie_timescale", &scale.to_string());
        }
        if recording {
            header.set("cluster_time_limit", "500");
            header.set("cluster_size_limit", "1048576");
            header.set("flush_packets", "1");
            // A missing optional camera/audio packet cannot hold the screen in the
            // default ten-second interleave queue.
            unsafe {
                (*output.as_mut_ptr()).max_interleave_delta = 100_000;
            }
        }
        let mut movflags = Vec::new();
        if options.mux.is_some_and(|mux| mux.fast_start) && !first_pass {
            movflags.push("faststart");
        }
        // Without this the MP4 and MOV muxers keep a fixed list of keys only.
        if free_form {
            movflags.push("use_metadata_tags");
        }
        if !movflags.is_empty() {
            header.set("movflags", &format!("+{}", movflags.join("+")));
        }
        // A RIFF header cannot hold sizes past 4 GiB (about 6 h of 48 kHz stereo
        // PCM). "auto" reserves room so the trailer can switch to RF64 then; smaller
        // files stay ordinary RIFF with one reserved JUNK chunk.
        if output.format().name() == "wav" {
            header.set("rf64", "auto");
        }
        output.write_header_with(header)?;
        if let (Some(track), Some(stream)) = (subtitles, subtitle_stream) {
            crate::subtitles::write_packets(&mut output, stream, track)?;
        }
        Ok(Self {
            output,
            videos: video_outs,
            audios: audio_outs,
            path: path.to_owned(),
            recording,
            chapter_clock,
        })
    }

    fn set_title(
        output: &mut ffmpeg::format::context::Output,
        stream: usize,
        title: &Option<String>,
    ) {
        if let (Some(title), Some(mut s)) = (title, output.stream_mut(stream)) {
            let mut metadata = Dictionary::new();
            metadata.set("title", title);
            s.set_metadata(metadata);
        }
    }

    fn add_video(
        output: &mut ffmpeg::format::context::Output,
        v: &VideoStream,
        global_header: bool,
        writer_options: &crate::WriterOptions,
        recording: bool,
    ) -> Result<VideoOut> {
        let s = &v.settings;
        let codec = encoder::find_by_name(&s.encoder)
            .ok_or_else(|| MediaError::Unsupported(format!("video encoder {}", s.encoder)))?;
        let pixel = if writer_options.preserve_alpha {
            if !matches!(s.encoder.as_str(), "ffv1" | "png") {
                return Err(MediaError::Unsupported(
                    "RGBA preservation requires FFV1 or PNG".into(),
                ));
            }
            let formats: Vec<_> = codec
                .video()?
                .formats()
                .map(Iterator::collect)
                .unwrap_or_default();
            [Pixel::BGRA, Pixel::RGBA]
                .into_iter()
                .find(|pixel| formats.contains(pixel))
                .ok_or_else(|| {
                    MediaError::Unsupported("encoder has no lossless RGBA pixel format".into())
                })?
        } else {
            choose_pixel_format(&codec)
        };
        let time_base = Rational::new(s.frame_rate.den as i32, s.frame_rate.num as i32);
        let mut stream = output.add_stream(codec)?;
        let stream_index = stream.index();
        let mut context = codec::context::Context::new_with_codec(codec);
        if global_header {
            // Preserve codec defaults, notably CLOSED_GOP across analysis/output passes.
            // SAFETY: this context is exclusively owned and flags is a plain bit field.
            unsafe {
                (*context.as_mut_ptr()).flags |= ffmpeg::ffi::AV_CODEC_FLAG_GLOBAL_HEADER as i32;
            }
        }
        let mut enc = context.encoder().video()?;
        // Encoders need even dimensions for 4:2:0 / 4:2:2 chroma.
        let (w, h) = if writer_options.preserve_alpha {
            (s.width.max(1), s.height.max(1))
        } else {
            ((s.width & !1).max(2), (s.height & !1).max(2))
        };
        enc.set_width(w);
        enc.set_height(h);
        enc.set_format(pixel);
        // Under the BT.709 convention the stream says how its pictures were made.
        let described = pixel.descriptor().is_some_and(|desc| {
            // Only a conversion to YUV uses a limited-range matrix. Palette and
            // RGB codecs (including lossless alpha copies) keep their own format.
            let flags = unsafe { (*desc.as_ptr()).flags };
            desc.nb_components() >= 3
                && flags
                    & (ffmpeg::ffi::AV_PIX_FMT_FLAG_RGB | ffmpeg::ffi::AV_PIX_FMT_FLAG_PAL) as u64
                    == 0
        });
        if described {
            // SAFETY: this context is exclusively owned; these are plain fields.
            unsafe {
                let raw = enc.as_mut_ptr();
                (*raw).colorspace = ffmpeg::ffi::AVColorSpace::AVCOL_SPC_BT709;
                (*raw).color_primaries = ffmpeg::ffi::AVColorPrimaries::AVCOL_PRI_BT709;
                (*raw).color_trc = ffmpeg::ffi::AVColorTransferCharacteristic::AVCOL_TRC_BT709;
                (*raw).color_range = ffmpeg::ffi::AVColorRange::AVCOL_RANGE_MPEG;
            }
        }
        enc.set_time_base(time_base);
        enc.set_frame_rate(Some(Rational::new(
            s.frame_rate.num as i32,
            s.frame_rate.den as i32,
        )));
        if let Some(gop) = s.keyframe_interval {
            enc.set_gop(gop);
        }
        let (bitrate, maxrate, mut options) = rate_options(&s.encoder, s.rate, s.preset.as_deref());
        if recording {
            enc.set_max_b_frames(0);
            if s.encoder == "libx264" || s.encoder == "libx265" {
                options.set("tune", "zerolatency");
            } else if s.encoder.ends_with("_nvenc") {
                options.set("rc-lookahead", "0");
                options.set("zerolatency", "1");
            } else if s.encoder.ends_with("_qsv") {
                options.set("async_depth", "1");
            }
        }
        if let Some(b) = bitrate {
            enc.set_bit_rate(b);
        }
        if let Some(m) = maxrate {
            enc.set_max_bit_rate(m);
        }
        // SAFETY: the context is exclusively borrowed and Stats owns any supplied buffer.
        let stats = unsafe {
            crate::encode_pass::Stats::configure(
                enc.as_mut_ptr(),
                &s.encoder,
                &writer_options.pass,
                &mut options,
            )
        }?;
        let encoder = enc.open_as_with(codec, options)?;
        stream.set_parameters(&encoder);
        stream.set_time_base(time_base);
        stream.set_avg_frame_rate(Rational::new(
            s.frame_rate.num as i32,
            s.frame_rate.den as i32,
        ));
        Self::set_title(output, stream_index, &v.title);
        let input_pixel = match v.input {
            InputFormat::Rgba => Pixel::RGBA,
            InputFormat::Bgra => Pixel::BGRA,
        };
        let mut scaler =
            scaling::Context::get(input_pixel, w, h, pixel, w, h, scaling::Flags::BICUBIC)?;
        let mut output_frame = frame::Video::new(pixel, w, h);
        if described {
            // ProRes writes the colour description from each frame into its picture header.
            output_frame.set_color_space(encoder.colorspace());
            output_frame.set_color_range(encoder.color_range());
            output_frame.set_color_primaries(encoder.color_primaries());
            output_frame.set_color_transfer_characteristic(encoder.color_transfer_characteristic());
            // SAFETY: the context pointer is valid for the lifetime of `scaler`;
            // sws_getCoefficients returns pointers to static tables. Full-range RGB
            // in, BT.709 limited range out.
            unsafe {
                ffmpeg::ffi::sws_setColorspaceDetails(
                    scaler.as_mut_ptr(),
                    ffmpeg::ffi::sws_getCoefficients(ffmpeg::ffi::SWS_CS_DEFAULT),
                    1,
                    ffmpeg::ffi::sws_getCoefficients(ffmpeg::ffi::SWS_CS_ITU709),
                    0,
                    0,
                    1 << 16,
                    1 << 16,
                );
            }
        }
        Ok(VideoOut {
            progress: crate::RecordingStreamProgress::new(stream_index),
            encoder,
            stats,
            stream: stream_index,
            scaler,
            input: frame::Video::new(input_pixel, w, h),
            output: output_frame,
            time_base,
            index: 0,
        })
    }

    fn add_audio(
        output: &mut ffmpeg::format::context::Output,
        a: &AudioStream,
        global_header: bool,
    ) -> Result<AudioOut> {
        let s = &a.settings;
        let codec = encoder::find_by_name(&s.encoder)
            .ok_or_else(|| MediaError::Unsupported(format!("audio encoder {}", s.encoder)))?;
        let small_last_frame = codec
            .capabilities()
            .contains(codec::Capabilities::SMALL_LAST_FRAME);
        let format = choose_sample_format(&codec);
        let layout = ChannelLayout::default(s.channels as i32);
        let mut stream = output.add_stream(codec)?;
        let stream_index = stream.index();
        let mut context = codec::context::Context::new_with_codec(codec);
        if global_header {
            // SAFETY: preserve defaults in this exclusively owned context.
            unsafe {
                (*context.as_mut_ptr()).flags |= ffmpeg::ffi::AV_CODEC_FLAG_GLOBAL_HEADER as i32;
            }
        }
        let mut enc = context.encoder().audio()?;
        let rate = encoder_rate(&codec, s.sample_rate);
        enc.set_rate(rate as i32);
        enc.set_channel_layout(layout);
        enc.set_format(format);
        enc.set_time_base(Rational::new(1, rate as i32));
        if let Some(b) = s.bitrate {
            enc.set_bit_rate(b as usize);
        }
        let encoder = enc.open_as_with(codec, Dictionary::new())?;
        stream.set_parameters(&encoder);
        stream.set_time_base(Rational::new(1, rate as i32));
        Self::set_title(output, stream_index, &a.title);
        let frame_size = encoder.frame_size() as usize;
        let rate_converter = (rate != s.sample_rate)
            .then(|| RateConverter::new(s.channels as usize, s.sample_rate, rate))
            .transpose()?;
        let resampler = resampling::Context::get(
            Sample::F32(SampleType::Packed),
            layout,
            rate,
            format,
            layout,
            rate,
        )?;
        Ok(AudioOut {
            progress: crate::RecordingStreamProgress::new(stream_index),
            encoder,
            stream: stream_index,
            rate_converter,
            resampler,
            frame_size,
            small_last_frame,
            channels: s.channels as usize,
            pending: Vec::new(),
            pts: 0,
            rate,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Flushes all complete encoded packets without ending the recording. Incomplete
    /// audio codec blocks and encoder-buffered frames are deliberately not claimed.
    pub fn checkpoint_recording(&mut self) -> Result<crate::RecordingProgress> {
        if !self.recording {
            return Err(MediaError::Unsupported(
                "checkpoints require a recording writer".into(),
            ));
        }
        let media_bytes = crate::recording::flush(&mut self.output, &self.path)?;
        let streams = self
            .videos
            .iter()
            .map(|video| video.progress.clone())
            .chain(self.audios.iter().map(|audio| audio.progress.clone()))
            .collect();
        Ok(crate::RecordingProgress {
            media_bytes,
            streams,
        })
    }

    /// Encodes one RGBA frame into the first video stream.
    pub fn write_video(&mut self, rgba: &[u8], width: u32, height: u32) -> Result<()> {
        self.write_video_to(0, rgba, width, height)
    }

    /// Encodes one frame (tightly packed, in the stream's input format) into video
    /// stream `index`. Larger frames are cropped at the top left; smaller ones
    /// leave the rest opaque black. Supplied alpha is retained in alpha-preserving mode.
    pub fn write_video_to(
        &mut self,
        index: usize,
        pixels: &[u8],
        width: u32,
        height: u32,
    ) -> Result<()> {
        let Some(video) = self.videos.get_mut(index) else {
            return Ok(());
        };
        input::copy_frame(&mut video.input, pixels, width, height);
        video.scaler.run(&video.input, &mut video.output)?;
        video.output.set_pts(Some(video.index));
        video.index += 1;
        video.encoder.send_frame(&video.output)?;
        Self::drain_video(&mut self.output, video)
    }

    /// Advances the presentation time of video stream `index` by `frames` without
    /// encoding (the previous picture stays on screen; used when a live source falls
    /// behind real time).
    pub fn skip_video_frames(&mut self, index: usize, frames: u64) {
        if let Some(video) = self.videos.get_mut(index) {
            video.index += frames as i64;
        }
    }

    fn drain_video(
        output: &mut ffmpeg::format::context::Output,
        video: &mut VideoOut,
    ) -> Result<()> {
        let stream_tb = output
            .stream(video.stream)
            .expect("stream exists")
            .time_base();
        let mut packet = ffmpeg::Packet::empty();
        loop {
            let result = video.encoder.receive_packet(&mut packet);
            // SAFETY: both fields belong to this live VideoOut; stats_out is borrowed only here.
            unsafe { video.stats.collect(video.encoder.as_ptr()) }?;
            match result {
                Ok(()) => {
                    packet.set_stream(video.stream);
                    packet.rescale_ts(video.time_base, stream_tb);
                    let mut progress = video.progress.clone();
                    progress.packet(
                        &packet,
                        stream_tb,
                        crate::timebase::ts_to_time(1, video.time_base),
                    );
                    packet.write_interleaved(output)?;
                    video.progress = progress;
                }
                Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::util::error::EAGAIN => {
                    return Ok(());
                }
                Err(ffmpeg::Error::Eof) => return Ok(()),
                Err(err) => return Err(err.into()),
            }
        }
    }

    /// Queues interleaved `f32` samples for the first audio stream.
    pub fn write_audio(&mut self, samples: &[f32]) -> Result<()> {
        self.write_audio_to(0, samples)
    }

    /// Queues interleaved `f32` samples (at the stream's rate and channel count).
    pub fn write_audio_to(&mut self, index: usize, samples: &[f32]) -> Result<()> {
        let Some(audio) = self.audios.get_mut(index) else {
            return Ok(());
        };
        match &mut audio.rate_converter {
            Some(converter) => converter.convert(samples, &mut audio.pending)?,
            None => audio.pending.extend_from_slice(samples),
        }
        let frame_samples = if audio.frame_size == 0 {
            1024
        } else {
            audio.frame_size
        };
        while audio.pending.len() >= frame_samples * audio.channels {
            let chunk: Vec<f32> = audio
                .pending
                .drain(..frame_samples * audio.channels)
                .collect();
            Self::encode_audio(&mut self.output, audio, &chunk)?;
        }
        Ok(())
    }

    fn encode_audio(
        output: &mut ffmpeg::format::context::Output,
        audio: &mut AudioOut,
        chunk: &[f32],
    ) -> Result<()> {
        let frames = chunk.len() / audio.channels;
        let layout = ChannelLayout::default(audio.channels as i32);
        let mut input = frame::Audio::new(Sample::F32(SampleType::Packed), frames, layout);
        input.set_rate(audio.rate);
        {
            let bytes = input.data_mut(0);
            for (i, s) in chunk.iter().enumerate() {
                bytes[i * 4..i * 4 + 4].copy_from_slice(&s.to_ne_bytes());
            }
        }
        let mut converted = frame::Audio::new(audio.encoder.format(), frames, layout);
        converted.set_rate(audio.rate);
        audio.resampler.run(&input, &mut converted)?;
        converted.set_pts(Some(audio.pts));
        audio.pts += frames as i64;
        audio.encoder.send_frame(&converted)?;
        Self::drain_audio(output, audio)
    }

    fn drain_audio(
        output: &mut ffmpeg::format::context::Output,
        audio: &mut AudioOut,
    ) -> Result<()> {
        let stream_tb = output
            .stream(audio.stream)
            .expect("stream exists")
            .time_base();
        let mut packet = ffmpeg::Packet::empty();
        loop {
            match audio.encoder.receive_packet(&mut packet) {
                Ok(()) => {
                    packet.set_stream(audio.stream);
                    packet.rescale_ts(Rational::new(1, audio.rate as i32), stream_tb);
                    let mut progress = audio.progress.clone();
                    progress.packet(&packet, stream_tb, Time::ZERO);
                    packet.write_interleaved(output)?;
                    audio.progress = progress;
                }
                Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::util::error::EAGAIN => {
                    return Ok(());
                }
                Err(ffmpeg::Error::Eof) => return Ok(()),
                Err(err) => return Err(err.into()),
            }
        }
    }

    /// Flushes encoders and finalizes the file.
    pub fn finish(mut self) -> Result<()> {
        for mut audio in std::mem::take(&mut self.audios) {
            if let Some(converter) = &mut audio.rate_converter {
                converter.flush(&mut audio.pending)?;
                // The flushed delay can complete more than one encoder frame.
                if audio.frame_size > 0 {
                    while audio.pending.len() > audio.frame_size * audio.channels {
                        let chunk: Vec<f32> = audio
                            .pending
                            .drain(..audio.frame_size * audio.channels)
                            .collect();
                        Self::encode_audio(&mut self.output, &mut audio, &chunk)?;
                    }
                }
            }
            // Pad the last partial frame with silence for fixed-frame-size encoders.
            if !audio.pending.is_empty() {
                let frame_samples = if audio.frame_size == 0 || audio.small_last_frame {
                    audio.pending.len() / audio.channels
                } else {
                    audio.frame_size
                };
                audio.pending.resize(frame_samples * audio.channels, 0.0);
                let chunk = std::mem::take(&mut audio.pending);
                Self::encode_audio(&mut self.output, &mut audio, &chunk)?;
            }
            audio.encoder.send_eof()?;
            Self::drain_audio(&mut self.output, &mut audio)?;
        }
        for mut video in std::mem::take(&mut self.videos) {
            video.encoder.send_eof()?;
            Self::drain_video(&mut self.output, &mut video)?;
            drop(video.encoder);
            video.stats.finish()?;
        }
        self.output.write_trailer()?;
        if let Some(mut clock) = self.chapter_clock {
            drop(self.output);
            mp4_chapter_clock::correct(&mut clock.file, &clock.starts, clock.end)?;
        }
        Ok(())
    }
}

/// Whether a video encoder exists in this FFmpeg build and can actually be opened on
/// this machine (hardware encoders fail without a matching GPU/driver).
pub fn video_encoder_available(name: &str) -> bool {
    static CACHE: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(v) = cache.lock().ok().and_then(|c| c.get(name).copied()) {
        return v;
    }
    let ok = probe_encoder(name);
    if let Ok(mut c) = cache.lock() {
        c.insert(name.to_owned(), ok);
    }
    ok
}

fn probe_encoder(name: &str) -> bool {
    crate::init();
    let Some(codec) = encoder::find_by_name(name) else {
        return false;
    };
    let Ok(mut enc) = codec::context::Context::new_with_codec(codec)
        .encoder()
        .video()
    else {
        return false;
    };
    enc.set_width(256);
    enc.set_height(256);
    enc.set_format(choose_pixel_format(&codec));
    enc.set_time_base(Rational::new(1, 30));
    enc.set_frame_rate(Some(Rational::new(30, 1)));
    enc.open_as_with(codec, Dictionary::new()).is_ok()
}

#[cfg(test)]
mod rate_tests;
