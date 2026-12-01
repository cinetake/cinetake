//! Presentation audit for a privately owned, closed B1 H264/AAC MP4 output.
//!
//! This is intentionally not a general media probe. It decodes both AV streams
//! through drain, retains AAC priming/padding, reads the actual MP4 edit mapping,
//! and refuses clocks it cannot reconcile. The caller must keep this unpublished
//! file exclusively owned and use the primary-files-only input scope. Native/OS
//! calls are synchronous; cancellation is polled between calls and sample blocks.

use std::cmp::Ordering as Cmp;
use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use ct_model::{FrameRate, Time};
use ffmpeg::packet::Ref as _;
use ffmpeg_next as ffmpeg;

use crate::{MediaError, Result};
use clock::Clock;

mod clock;
mod mp4;

const MAX_PENDING: usize = 256;
const MAX_PACKETS: u64 = 16_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordingPresentation {
    /// Actual common presentation origin, before normalization, in flicks.
    pub origin: Time,
    /// Disclosure read from the exact audited MP4, including a reused render.
    pub synthetic_reasons: Vec<String>,
    pub video: PresentedVideo,
    pub audio: PresentedAudio,
    /// Maximum actual presented AV end relative to `origin`.
    pub end: Time,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresentedVideo {
    pub stream_index: usize,
    pub size: [u32; 2],
    pub frame_rate: FrameRate,
    /// Actual decoded and presented frames (discarded video is refused).
    pub frames: u64,
    pub first: Time,
    pub end: Time,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresentedAudio {
    pub stream_index: usize,
    pub sample_rate: u32,
    pub channels: u16,
    /// Sample frames per channel, including decoded priming and tail padding.
    pub decoded_samples: u64,
    pub presented_samples: u64,
    /// Decoded samples excluded at the beginning by skip data/edit mapping.
    pub leading_skipped_samples: u64,
    /// Decoded samples excluded at the end by skip data, packet extent or edit.
    pub trailing_padding_samples: u64,
    pub first: Time,
    pub end: Time,
}

pub fn audit_recording(path: &Path, cancel: &AtomicBool) -> Result<RecordingPresentation> {
    check_cancel(cancel)?;
    crate::init();
    let mut pinned = open_pinned(path)?;
    let before = pinned.metadata()?;
    require(before.is_file(), "recording is not a regular file")?;
    let movie = mp4::read(&mut pinned, cancel)?;
    check_cancel(cancel)?;
    let mut input = crate::restricted_input::open(path)?;
    require(
        input.format().name().split(',').any(|v| v == "mp4"),
        "MP4 demuxer required",
    )?;
    require(
        input.streams().len() == movie.tracks.len(),
        "native/raw MP4 track inventory differs",
    )?;

    let mut video = None;
    let mut audio = None;
    let mut chapters = Vec::new();
    for stream in input.streams() {
        let id = u32::try_from(stream.id()).map_err(|_| uncertain("invalid native track ID"))?;
        let track = movie
            .tracks
            .iter()
            .find(|t| t.id == id)
            .ok_or_else(|| uncertain("native track ID absent from MP4"))?;
        let parameters = stream.parameters();
        match parameters.medium() {
            ffmpeg::media::Type::Video => {
                require(
                    video.is_none()
                        && track.kind == *b"vide"
                        && parameters.id() == ffmpeg::codec::Id::H264,
                    "exactly one ordinary H264 video required",
                )?;
                video = Some(Video::new(&stream, track)?);
            }
            ffmpeg::media::Type::Audio => {
                require(
                    audio.is_none()
                        && track.kind == *b"soun"
                        && parameters.id() == ffmpeg::codec::Id::AAC,
                    "exactly one AAC audio required",
                )?;
                audio = Some(Audio::new(&stream, track)?);
            }
            ffmpeg::media::Type::Data => {
                // The writer's QuickTime chapter track: explicitly referenced by
                // an AV track, `text` handler/tag, BIN_DATA demux representation.
                let tag = unsafe { (*parameters.as_ptr()).codec_tag };
                require(
                    track.kind == *b"text"
                        && parameters.id() == ffmpeg::codec::Id::BIN_DATA
                        && tag == u32::from_le_bytes(*b"text"),
                    "unrecognized metadata/data stream",
                )?;
                require(
                    movie.tracks.iter().any(|t| t.chapter_ids.contains(&id)),
                    "unreferenced chapter data track",
                )?;
                chapters.push(stream.index());
            }
            _ => return Err(uncertain("unexpected subtitle/attachment/AV stream")),
        }
    }
    let mut video = video.ok_or(MediaError::NoStream("H264 video"))?;
    let mut audio = audio.ok_or(MediaError::NoStream("AAC audio"))?;
    require(
        chapters.len() <= 1,
        "multiple chapter tracks are unsupported",
    )?;
    for track in &movie.tracks {
        for id in &track.chapter_ids {
            require(
                movie
                    .tracks
                    .iter()
                    .any(|t| t.id == *id && t.kind == *b"text"),
                "dangling chapter reference",
            )?;
        }
    }

    let mut packets = 0u64;
    loop {
        check_cancel(cancel)?;
        let mut packet = ffmpeg::Packet::empty();
        match packet.read(&mut input) {
            Ok(()) => {}
            Err(ffmpeg::Error::Eof) => break,
            Err(error) => return Err(error.into()),
        }
        packets += 1;
        require(packets <= MAX_PACKETS, "recording packet limit exceeded")?;
        require(!packet.is_corrupt(), "corrupt input packet")?;
        if packet.stream() == video.index {
            video.send(&packet, cancel)?;
        } else if packet.stream() == audio.index {
            audio.send(&packet, cancel)?;
        } else {
            require(
                chapters.contains(&packet.stream()),
                "packet has an unrecognized stream",
            )?;
        }
    }
    check_cancel(cancel)?;
    let mut eof_check = ffmpeg::Packet::empty();
    require(
        matches!(eof_check.read(&mut input), Err(ffmpeg::Error::Eof)),
        "demux EOF was not stable",
    )?;
    video.decoder.send_eof()?;
    video.receive(true, cancel)?;
    audio.decoder.send_eof()?;
    audio.receive(true, cancel)?;
    require(
        video.pending.is_empty() && audio.pending.is_empty(),
        "packets remain unmatched after decoder drain",
    )?;
    let metadata = input.metadata();
    let synthetic_reasons = if metadata.get("synthetic_media") == Some("true") {
        let value = metadata.get("ai_disclosure").unwrap_or("");
        require(
            !value.trim().is_empty(),
            "marked render has no disclosure reasons",
        )?;
        value
            .split(',')
            .map(|part| part.trim().to_owned())
            .collect()
    } else {
        Vec::new()
    };
    let result = finish(video, audio, synthetic_reasons)?;
    check_cancel(cancel)?;
    let after = pinned.metadata()?;
    require(
        before.len() == after.len() && before.modified()? == after.modified()?,
        "recording changed during audit",
    )?;
    Ok(result)
}

fn open_pinned(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1); // FILE_SHARE_READ; no writes/deletion while audited.
    }
    Ok(options.open(path)?)
}

fn finish(
    video: Video,
    audio: Audio,
    synthetic_reasons: Vec<String>,
) -> Result<RecordingPresentation> {
    let vf = video
        .first
        .ok_or_else(|| uncertain("no decoded video frames"))?;
    let ve = video
        .end
        .ok_or_else(|| uncertain("video endpoint absent"))?;
    let af = audio
        .first
        .ok_or_else(|| uncertain("no presented audio samples"))?;
    let ae = audio
        .end
        .ok_or_else(|| uncertain("audio endpoint absent"))?;
    require(
        audio.decoded
            == audio
                .presented
                .checked_add(audio.leading)
                .and_then(|n| n.checked_add(audio.trailing))
                .ok_or_else(|| uncertain("audio count overflow"))?,
        "decoded/presented audio counts disagree",
    )?;
    require(
        ae.sub(af)?.exact_samples(audio.rate)?
            == i64::try_from(audio.presented).map_err(|_| uncertain("sample count overflow"))?,
        "presented audio duration/count mismatch",
    )?;
    let origin = vf.min(af)?;
    let end = ve.max(ae)?.sub(origin)?;
    require(
        end.compare(Clock::new(86_400, 1)?)? != Cmp::Greater,
        "presented recording exceeds 24 hours",
    )?;
    Ok(RecordingPresentation {
        origin: origin.ticks()?,
        synthetic_reasons,
        video: PresentedVideo {
            stream_index: video.index,
            size: video.size,
            frame_rate: video.rate,
            frames: video.frames,
            first: vf.sub(origin)?.ticks()?,
            end: ve.sub(origin)?.ticks()?,
        },
        audio: PresentedAudio {
            stream_index: audio.index,
            sample_rate: audio.rate,
            channels: audio.channels,
            decoded_samples: audio.decoded,
            presented_samples: audio.presented,
            leading_skipped_samples: audio.leading,
            trailing_padding_samples: audio.trailing,
            first: af.sub(origin)?.ticks()?,
            end: ae.sub(origin)?.ticks()?,
        },
        end: end.ticks()?,
    })
}

#[derive(Clone, Copy)]
struct PacketInfo {
    duration: i64,
    discard: bool,
    skip: Option<(u32, u32)>,
}

fn register(pending: &mut BTreeMap<i64, PacketInfo>, packet: &ffmpeg::Packet) -> Result<()> {
    let pts = packet.pts().ok_or_else(|| uncertain("packet has no PTS"))?;
    require(
        packet.duration() > 0 && packet.dts().is_some(),
        "packet duration/DTS absent",
    )?;
    require(
        pending.len() < MAX_PENDING && !pending.contains_key(&pts),
        "excessive reordering or duplicate packet PTS",
    )?;
    let mut skip = None;
    for data in packet.side_data() {
        match data.kind() {
            ffmpeg::packet::side_data::Type::SkipSamples => {
                require(skip.is_none(), "duplicate packet skip metadata")?;
                skip = Some(skip_samples(data.data())?);
            }
            ffmpeg::packet::side_data::Type::NewExtraData
            | ffmpeg::packet::side_data::Type::ParamChange => {
                return Err(uncertain("codec configuration changes within output"));
            }
            _ => {}
        }
    }
    let discard = unsafe { (*packet.as_ptr()).flags & ffmpeg::ffi::AV_PKT_FLAG_DISCARD != 0 };
    pending.insert(
        pts,
        PacketInfo {
            duration: packet.duration(),
            discard,
            skip,
        },
    );
    Ok(())
}

fn frame_pts(frame: &ffmpeg::Frame) -> Result<i64> {
    require(
        !frame.is_corrupt() && unsafe { (*frame.as_ptr()).decode_error_flags == 0 },
        "corrupt/error-marked decoded frame",
    )?;
    let pts = frame
        .pts()
        .ok_or_else(|| uncertain("decoded frame has no original PTS"))?;
    if let Some(best) = frame.timestamp() {
        require(
            best == pts,
            "reconstructed and original frame timestamps disagree",
        )?;
    }
    Ok(pts)
}

fn skip_samples(bytes: &[u8]) -> Result<(u32, u32)> {
    require(
        bytes.len() == 10 && bytes[8] <= 1 && bytes[9] <= 1,
        "unsupported sample skip metadata",
    )?;
    Ok((
        u32::from_le_bytes(bytes[..4].try_into().unwrap()),
        u32::from_le_bytes(bytes[4..8].try_into().unwrap()),
    ))
}

fn check_track(stream: &ffmpeg::Stream<'_>, track: &mp4::Track) -> Result<mp4::Edit> {
    let base = stream.time_base();
    require(
        base.0 == 1 && base.1 > 0 && base.1 as u32 == track.scale,
        "native and MP4 timescales differ",
    )?;
    let edit = track.edit.ok_or_else(|| uncertain("AV edit absent"))?;
    require(
        Clock::timestamp(stream.start_time(), base)? == edit.first,
        "native/edit presentation origins disagree",
    )?;
    Ok(edit)
}

struct Video {
    decoder: ffmpeg::decoder::Video,
    index: usize,
    base: ffmpeg::Rational,
    rate: FrameRate,
    size: [u32; 2],
    edit: mp4::Edit,
    pending: BTreeMap<i64, PacketInfo>,
    first: Option<Clock>,
    end: Option<Clock>,
    raw_end: Option<Clock>,
    frames: u64,
}

impl Video {
    fn new(stream: &ffmpeg::Stream<'_>, track: &mp4::Track) -> Result<Self> {
        let edit = check_track(stream, track)?;
        let native_rate = stream.avg_frame_rate();
        require(
            native_rate.0 > 0
                && native_rate.1 > 0
                && native_rate.0 >= native_rate.1
                && i64::from(native_rate.0) <= 120 * i64::from(native_rate.1),
            "unsupported recording frame rate",
        )?;
        let mut a = native_rate.0 as u32;
        let mut b = native_rate.1 as u32;
        while b != 0 {
            (a, b) = (b, a % b);
        }
        let rate = FrameRate {
            num: native_rate.0 as u32 / a,
            den: native_rate.1 as u32 / a,
        };
        let mut context =
            ffmpeg::codec::context::Context::from_parameters(stream.parameters())?.decoder();
        context.set_packet_time_base(stream.time_base());
        unsafe {
            (*context.as_mut_ptr()).err_recognition = ffmpeg::ffi::AV_EF_CRCCHECK
                | ffmpeg::ffi::AV_EF_BITSTREAM
                | ffmpeg::ffi::AV_EF_BUFFER
                | ffmpeg::ffi::AV_EF_EXPLODE;
        }
        let decoder = context.video()?;
        let size = [decoder.width(), decoder.height()];
        require(
            size.iter().all(|v| (2..=8192).contains(v))
                && u64::from(size[0]) * u64::from(size[1]) <= 40_000_000,
            "unsupported recording dimensions",
        )?;
        Ok(Self {
            decoder,
            index: stream.index(),
            base: stream.time_base(),
            rate,
            size,
            edit,
            pending: BTreeMap::new(),
            first: None,
            end: None,
            raw_end: None,
            frames: 0,
        })
    }

    fn send(&mut self, packet: &ffmpeg::Packet, cancel: &AtomicBool) -> Result<()> {
        register(&mut self.pending, packet)?;
        self.decoder.send_packet(packet)?;
        self.receive(false, cancel)
    }

    fn receive(&mut self, draining: bool, cancel: &AtomicBool) -> Result<()> {
        loop {
            check_cancel(cancel)?;
            let mut frame = ffmpeg::frame::Video::empty();
            match self.decoder.receive_frame(&mut frame) {
                Ok(()) => {}
                Err(ffmpeg::Error::Eof) if draining => return Ok(()),
                Err(ffmpeg::Error::Other { errno })
                    if errno == ffmpeg::error::EAGAIN && !draining =>
                {
                    return Ok(());
                }
                Err(error) => return Err(error.into()),
            }
            let pts = frame_pts(&frame)?;
            let packet = self
                .pending
                .remove(&pts)
                .ok_or_else(|| uncertain("video frame does not match one packet"))?;
            require(
                !packet.discard && packet.skip.is_none(),
                "discarded/skipped video is outside this recording profile",
            )?;
            require(
                [frame.width(), frame.height()] == self.size,
                "video dimensions changed",
            )?;
            let first = Clock::timestamp(pts, self.base)?;
            let period = Clock::timestamp(packet.duration, self.base)?;
            require(
                period == Clock::new(i128::from(self.rate.den), i128::from(self.rate.num))?,
                "video packet duration disagrees with its constant frame grid",
            )?;
            if let Some(previous) = self.raw_end {
                require(previous == first, "decoded video PTS gap/overlap")?;
            }
            let raw_end = first.add(period)?;
            let visible_first = first.max(self.edit.first)?;
            let visible_end = raw_end.min(self.edit.end)?;
            require(
                visible_first.compare(visible_end)? == Cmp::Less,
                "decoded video frame lies outside its edit",
            )?;
            if let Some(previous) = self.end {
                require(previous == visible_first, "presented video gap/overlap")?;
            } else {
                require(
                    visible_first == self.edit.first,
                    "video does not start at its declared edit origin",
                )?;
                self.first = Some(visible_first);
            }
            self.end = Some(visible_end);
            self.raw_end = Some(raw_end);
            self.frames += 1;
            require(
                self.frames <= 86_400 * 120,
                "decoded video frame limit exceeded",
            )?;
        }
    }
}

struct Audio {
    decoder: ffmpeg::decoder::Audio,
    index: usize,
    base: ffmpeg::Rational,
    rate: u32,
    channels: u16,
    edit: mp4::Edit,
    pending: BTreeMap<i64, PacketInfo>,
    raw_end: Option<Clock>,
    first: Option<Clock>,
    end: Option<Clock>,
    decoded: u64,
    presented: u64,
    leading: u64,
    trailing: u64,
}

impl Audio {
    fn new(stream: &ffmpeg::Stream<'_>, track: &mp4::Track) -> Result<Self> {
        let edit = check_track(stream, track)?;
        let mut context =
            ffmpeg::codec::context::Context::from_parameters(stream.parameters())?.decoder();
        context.set_packet_time_base(stream.time_base());
        // Documented decoder flag: retain raw decoded samples and export their
        // skip metadata, rather than silently removing AAC priming first.
        unsafe {
            (*context.as_mut_ptr()).flags2 |= ffmpeg::ffi::AV_CODEC_FLAG2_SKIP_MANUAL;
            (*context.as_mut_ptr()).err_recognition = ffmpeg::ffi::AV_EF_CRCCHECK
                | ffmpeg::ffi::AV_EF_BITSTREAM
                | ffmpeg::ffi::AV_EF_BUFFER
                | ffmpeg::ffi::AV_EF_EXPLODE;
        }
        let decoder = context.audio()?;
        let rate = decoder.rate();
        let channels = decoder.channels();
        require(
            matches!(rate, 44_100 | 48_000) && matches!(channels, 1 | 2),
            "only mono/stereo 44.1/48 kHz AAC output supported",
        )?;
        require(
            unsafe { (*decoder.as_ptr()).profile == 1 },
            "AAC LC profile required",
        )?;
        require(
            decoder.format() == ffmpeg::format::Sample::F32(ffmpeg::format::sample::Type::Planar),
            "AAC float-planar decode required",
        )?;
        Ok(Self {
            decoder,
            index: stream.index(),
            base: stream.time_base(),
            rate,
            channels,
            edit,
            pending: BTreeMap::new(),
            raw_end: None,
            first: None,
            end: None,
            decoded: 0,
            presented: 0,
            leading: 0,
            trailing: 0,
        })
    }

    fn send(&mut self, packet: &ffmpeg::Packet, cancel: &AtomicBool) -> Result<()> {
        register(&mut self.pending, packet)?;
        self.decoder.send_packet(packet)?;
        self.receive(false, cancel)
    }

    fn receive(&mut self, draining: bool, cancel: &AtomicBool) -> Result<()> {
        loop {
            check_cancel(cancel)?;
            let mut frame = ffmpeg::frame::Audio::empty();
            match self.decoder.receive_frame(&mut frame) {
                Ok(()) => {}
                Err(ffmpeg::Error::Eof) if draining => return Ok(()),
                Err(ffmpeg::Error::Other { errno })
                    if errno == ffmpeg::error::EAGAIN && !draining =>
                {
                    return Ok(());
                }
                Err(error) => return Err(error.into()),
            }
            let pts = frame_pts(&frame)?;
            let packet = self
                .pending
                .remove(&pts)
                .ok_or_else(|| uncertain("audio frame does not match one packet"))?;
            require(
                frame.rate() == self.rate
                    && frame.channels() == self.channels
                    && frame.format()
                        == ffmpeg::format::Sample::F32(ffmpeg::format::sample::Type::Planar)
                    && frame.samples() == 1024,
                "AAC decode configuration/frame size changed",
            )?;
            require(
                frame.planes() == usize::from(self.channels),
                "missing AAC planes",
            )?;
            for channel in 0..frame.planes() {
                require(
                    frame.data(channel).len() >= 1024 * 4,
                    "truncated AAC sample plane",
                )?;
                for block in frame.plane::<f32>(channel).chunks(4096) {
                    check_cancel(cancel)?;
                    require(
                        block.iter().all(|v| v.is_finite()),
                        "nonfinite decoded audio sample",
                    )?;
                }
            }
            let frame_skip = frame
                .side_data(ffmpeg::frame::side_data::Type::SkipSamples)
                .map(|s| skip_samples(s.data()))
                .transpose()?;
            if let Some(expected) = packet.skip {
                require(
                    frame_skip == Some(expected),
                    "packet/frame skip metadata disagree",
                )?;
            }
            let skip = frame_skip.unwrap_or((0, 0));
            let start = Clock::timestamp(pts, self.base)?;
            let duration = Clock::timestamp(packet.duration, self.base)?;
            let packet_samples = duration.exact_samples(self.rate)?;
            require(
                (1..=1024).contains(&packet_samples),
                "AAC packet extent exceeds decoded samples",
            )?;
            if let Some(previous) = self.raw_end {
                require(previous == start, "decoded audio PTS gap/overlap")?;
            } else {
                let expected = self.edit.first.sub(Clock::new(
                    i128::from(self.edit.media_time),
                    i128::from(self.base.1),
                )?)?;
                require(
                    start == expected,
                    "AAC priming origin does not match the actual edit mapping",
                )?;
            }
            let raw_end = start.add(Clock::new(1024, i128::from(self.rate))?)?;
            let (begin, end) = audio_interval(
                start,
                self.rate,
                1024,
                packet_samples as u64,
                skip,
                self.edit,
            )?;
            let count = end - begin;
            require(
                !packet.discard || count == 0,
                "discard packet contains presented audio",
            )?;
            if count > 0 {
                require(
                    self.trailing == 0,
                    "presented audio resumes after discarded tail",
                )?;
                let first = start.add(Clock::new(i128::from(begin), i128::from(self.rate))?)?;
                let last = start.add(Clock::new(i128::from(end), i128::from(self.rate))?)?;
                if let Some(previous) = self.end {
                    require(
                        previous == first && begin == 0,
                        "presented audio gap/interior skip",
                    )?;
                } else {
                    require(
                        first == self.edit.first,
                        "presented audio misses its edit origin",
                    )?;
                    self.first = Some(first);
                }
                self.end = Some(last);
                self.presented += count;
            }
            if self.first.is_none() {
                require(
                    end == begin && begin == 1024,
                    "unexplained leading audio discard",
                )?;
            }
            if begin > 0 {
                require(self.presented == count, "interior leading audio discard")?;
            }
            self.leading += begin;
            self.trailing += 1024 - end;
            self.decoded += 1024;
            require(
                self.decoded <= 86_400 * u64::from(self.rate) + 2048,
                "decoded audio sample limit exceeded",
            )?;
            self.raw_end = Some(raw_end);
        }
    }
}

/// Exact intersection of decoded support, explicit skips, packet sample-table
/// extent and the MP4 edit. This does not extend or repair any interval.
fn audio_interval(
    start: Clock,
    rate: u32,
    samples: u64,
    packet_samples: u64,
    skip: (u32, u32),
    edit: mp4::Edit,
) -> Result<(u64, u64)> {
    require(
        u64::from(skip.0) + u64::from(skip.1) <= samples && packet_samples <= samples,
        "invalid audio skip/sample extent",
    )?;
    let raw_end = start.add(Clock::new(i128::from(samples), i128::from(rate))?)?;
    if raw_end.compare(edit.first)? != Cmp::Greater {
        return Ok((samples, samples));
    }
    if start.compare(edit.end)? != Cmp::Less {
        return Ok((0, 0));
    }
    let first = start
        .add(Clock::new(i128::from(skip.0), i128::from(rate))?)?
        .max(edit.first)?;
    let support_end = (samples - u64::from(skip.1)).min(packet_samples);
    let end = start
        .add(Clock::new(i128::from(support_end), i128::from(rate))?)?
        .min(edit.end)?;
    require(
        first.compare(end)? != Cmp::Greater,
        "skip and presentation extent conflict",
    )?;
    let begin = first.sub(start)?.exact_samples(rate)?;
    let end = end.sub(start)?.exact_samples(rate)?;
    require(
        begin >= 0 && end >= begin && end as u64 <= samples,
        "audio interval escapes decoded support",
    )?;
    Ok((begin as u64, end as u64))
}

fn uncertain(message: &str) -> MediaError {
    MediaError::Unsupported(format!("recording presentation uncertain: {message}"))
}

fn require(condition: bool, message: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(uncertain(message))
    }
}

fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Acquire) {
        Err(MediaError::Cancelled)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
