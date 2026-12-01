//! Text subtitle packet muxing. Payloads use the container's native text codec.

use crate::{MediaError, Result};
use ct_model::Time;
use ffmpeg_next as ffmpeg;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubtitleCodec {
    MovText,
    Srt,
    Ass,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SubtitleCue {
    pub start: Time,
    pub end: Time,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SubtitleTrack {
    pub codec: SubtitleCodec,
    /// ASS script header, or the built-in basic style when absent.
    pub header: Option<String>,
    pub cues: Vec<SubtitleCue>,
}

const ASS_HEADER: &str = "[Script Info]\nScriptType: v4.00+\nPlayResX: 1920\nPlayResY: 1080\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,48,&H00FFFFFF,&H00FFFFFF,&H00000000,&H80000000,0,0,0,0,100,100,0,0,1,2,0,2,40,40,64,1\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";

pub(crate) fn add_stream(
    output: &mut ffmpeg::format::context::Output,
    track: &SubtitleTrack,
) -> Result<usize> {
    let mut parameters = ffmpeg::codec::Parameters::new();
    parameters.set_medium(ffmpeg::media::Type::Subtitle);
    parameters.set_id(match track.codec {
        SubtitleCodec::MovText => ffmpeg::codec::Id::MOV_TEXT,
        SubtitleCodec::Srt => ffmpeg::codec::Id::SUBRIP,
        SubtitleCodec::Ass => ffmpeg::codec::Id::ASS,
    });
    if track.codec == SubtitleCodec::Ass {
        let header = track.header.as_deref().unwrap_or(ASS_HEADER).as_bytes();
        // SAFETY: FFmpeg owns this zero-padded allocation after assigning extradata;
        // Parameters drops it with avcodec_parameters_free. The size fits i32.
        unsafe {
            if header.len() > i32::MAX as usize {
                return Err(MediaError::Unsupported("subtitle header too large".into()));
            }
            let data = ffmpeg::ffi::av_mallocz(
                header.len() + ffmpeg::ffi::AV_INPUT_BUFFER_PADDING_SIZE as usize,
            )
            .cast::<u8>();
            if data.is_null() {
                return Err(MediaError::Unsupported("subtitle allocation failed".into()));
            }
            std::ptr::copy_nonoverlapping(header.as_ptr(), data, header.len());
            (*parameters.as_mut_ptr()).extradata = data;
            (*parameters.as_mut_ptr()).extradata_size = header.len() as i32;
        }
    }
    let mut stream = output.add_stream(None)?;
    stream.set_parameters(parameters);
    stream.set_time_base(ffmpeg::Rational::new(1, 1000));
    let mut metadata = ffmpeg::Dictionary::new();
    metadata.set("title", "Captions");
    stream.set_metadata(metadata);
    Ok(stream.index())
}

pub(crate) fn write_packets(
    output: &mut ffmpeg::format::context::Output,
    stream: usize,
    track: &SubtitleTrack,
) -> Result<()> {
    if track
        .cues
        .iter()
        .any(|cue| cue.start < Time::ZERO || cue.end <= cue.start)
    {
        return Err(MediaError::Unsupported(
            "invalid subtitle time range".into(),
        ));
    }
    let time_base = output
        .stream(stream)
        .ok_or(MediaError::BadStream(stream))?
        .time_base();
    // One timed-text track cannot contain overlapping MP4 samples. Partition the
    // timeline at cue boundaries and show all active text in each interval instead
    // of letting the muxer silently shift later overlapping samples out of sync.
    let flattened;
    let source = if track.codec == SubtitleCodec::MovText {
        flattened = flatten_mov_text(&track.cues);
        &flattened
    } else {
        &track.cues
    };
    let mut cues: Vec<_> = source.iter().collect();
    cues.sort_by_key(|cue| cue.start);
    for (index, cue) in cues.into_iter().enumerate() {
        if cue.start < Time::ZERO || cue.end <= cue.start {
            return Err(MediaError::Unsupported(
                "invalid subtitle time range".into(),
            ));
        }
        let bytes = match track.codec {
            SubtitleCodec::MovText => {
                let text = cue.text.as_bytes();
                let len = u16::try_from(text.len()).map_err(|_| {
                    MediaError::Unsupported("MP4 subtitle exceeds 65535 bytes".into())
                })?;
                let mut data = len.to_be_bytes().to_vec();
                data.extend_from_slice(text);
                data
            }
            SubtitleCodec::Srt => cue.text.as_bytes().to_vec(),
            SubtitleCodec::Ass => format!(
                "{index},0,Default,,0,0,0,,{}",
                cue.text.replace('\r', "").replace('\n', "\\N")
            )
            .into_bytes(),
        };
        let mut packet = ffmpeg::Packet::copy(&bytes);
        packet.set_stream(stream);
        packet.set_pts(Some(cue.start.as_millis()));
        packet.set_dts(Some(cue.start.as_millis()));
        packet.set_duration((cue.end - cue.start).as_millis().max(1));
        packet.set_flags(ffmpeg::packet::Flags::KEY);
        packet.rescale_ts(ffmpeg::Rational::new(1, 1000), time_base);
        packet.write_interleaved(output)?;
    }
    Ok(())
}

fn flatten_mov_text(cues: &[SubtitleCue]) -> Vec<SubtitleCue> {
    use std::collections::{BTreeMap, BTreeSet};
    let mut events: BTreeMap<Time, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
    for (index, cue) in cues.iter().enumerate() {
        events.entry(cue.start).or_default().0.push(index);
        events.entry(cue.end).or_default().1.push(index);
    }
    let mut active = BTreeSet::new();
    let mut result: Vec<SubtitleCue> = Vec::new();
    let mut events = events.into_iter().peekable();
    while let Some((start, (begins, ends))) = events.next() {
        for index in ends {
            active.remove(&index);
        }
        active.extend(begins);
        let Some(&(end, _)) = events.peek() else {
            break;
        };
        if active.is_empty() {
            continue;
        }
        let text = active
            .iter()
            .map(|&index| cues[index].text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        if let Some(previous) = result.last_mut()
            && previous.end == start
            && previous.text == text
        {
            previous.end = end;
        } else {
            result.push(SubtitleCue { start, end, text });
        }
    }
    result
}
