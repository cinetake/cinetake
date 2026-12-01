//! What a container says about its streams beyond [`ct_model::MediaInfo`]: how many
//! there are of any kind, where each audio and video stream starts on the file's
//! own clock, and the colour description of each video stream.
//!
//! An importer that has to judge a foreign file against a declaration needs these
//! (stream limits, colour restrictions, a normalized presentation clock). Nothing
//! is decoded here.

use std::path::Path;

use ct_model::Time;
use ffmpeg_next as ffmpeg;
use ffmpeg_next::format::stream::Disposition;
use ffmpeg_next::media::Type;

use crate::error::{MediaError, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamLayout {
    /// Every stream of the container, whatever its kind.
    pub streams: usize,
    pub video: Vec<VideoLayout>,
    pub audio: Vec<AudioLayout>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoLayout {
    /// Stream index inside the container.
    pub index: usize,
    /// Start of the stream after the earliest start of any audio or video stream.
    pub start: Time,
    /// Colour primaries, transfer characteristics and matrix coefficients as their
    /// ITU-T H.273 code points; 2 is "unspecified".
    pub primaries: u32,
    pub transfer: u32,
    pub matrix: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioLayout {
    pub index: usize,
    /// Start of the stream after the earliest start of any audio or video stream.
    pub start: Time,
    /// How long the stream is by the container's own statement, after its edit
    /// list where it has one; `None` where the container states no length. An AAC
    /// stream in MP4 decodes to more samples than this: the padding that fills its
    /// last frame is not presented.
    pub duration: Option<Time>,
}

/// Reads the layout of a media file from its headers.
pub fn stream_layout(path: &Path) -> Result<StreamLayout> {
    crate::init();
    let input = crate::restricted_input::open(path).map_err(|source| MediaError::Open {
        path: path.to_owned(),
        source,
    })?;
    let mut starts = Vec::new();
    let (mut video, mut audio) = (Vec::new(), Vec::new());
    for stream in input.streams() {
        let parameters = stream.parameters();
        let kind = parameters.medium();
        if !matches!(kind, Type::Video | Type::Audio)
            || stream.disposition().contains(Disposition::ATTACHED_PIC)
        {
            continue;
        }
        // A stream without a start begins with the file.
        let base = stream.time_base();
        let start = Some(stream.start_time())
            .filter(|start| *start != ffmpeg::ffi::AV_NOPTS_VALUE && base.denominator() > 0)
            .and_then(|start| {
                Time::checked_from_rational(
                    start,
                    base.numerator() as i64,
                    base.denominator() as i64,
                )
            })
            .unwrap_or(Time::ZERO);
        starts.push(start);
        if kind == Type::Video {
            // SAFETY: the parameters belong to `stream`, which outlives this read
            // of three plain integer fields.
            let (primaries, transfer, matrix) = unsafe {
                let raw = &*parameters.as_ptr();
                (
                    raw.color_primaries as u32,
                    raw.color_trc as u32,
                    raw.color_space as u32,
                )
            };
            video.push(VideoLayout {
                index: stream.index(),
                start,
                primaries,
                transfer,
                matrix,
            });
        } else {
            let duration = Some(stream.duration())
                .filter(|length| *length > 0 && base.denominator() > 0)
                .and_then(|length| {
                    Time::checked_from_rational(
                        length,
                        base.numerator() as i64,
                        base.denominator() as i64,
                    )
                });
            audio.push(AudioLayout {
                index: stream.index(),
                start,
                duration,
            });
        }
    }
    let origin = starts.iter().copied().min().unwrap_or(Time::ZERO);
    for stream in &mut video {
        stream.start = Time::from_ticks(stream.start.ticks() - origin.ticks());
    }
    for stream in &mut audio {
        stream.start = Time::from_ticks(stream.start.ticks() - origin.ticks());
    }
    Ok(StreamLayout {
        streams: input.streams().count(),
        video,
        audio,
    })
}

/// What one stream of a container holds, counted without decoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamExtent {
    /// Stream index inside the container.
    pub index: usize,
    pub packets: u64,
    /// The payload bytes of those packets together.
    pub bytes: u64,
}

/// Reads a media file to its end and counts the packets of every stream and their
/// bytes. A stream with one frame in each packet holds as many frames as packets,
/// and a PCM stream as many sample frames as its bytes divide by the size of one.
/// A caller that has to know a count exactly, and not from the rounded duration a
/// container states, reads it here at the cost of the file's bytes, not of a decode.
pub fn stream_extents(path: &Path) -> Result<Vec<StreamExtent>> {
    crate::init();
    let mut input = crate::restricted_input::open(path).map_err(|source| MediaError::Open {
        path: path.to_owned(),
        source,
    })?;
    let mut extents: Vec<StreamExtent> = input
        .streams()
        .map(|stream| StreamExtent {
            index: stream.index(),
            packets: 0,
            bytes: 0,
        })
        .collect();
    for (stream, packet) in input.packets() {
        if let Some(extent) = extents
            .iter_mut()
            .find(|extent| extent.index == stream.index())
        {
            extent.packets += 1;
            extent.bytes += packet.size() as u64;
        }
    }
    Ok(extents)
}
