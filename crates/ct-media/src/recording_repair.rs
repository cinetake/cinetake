//! Packet-copy recovery of interrupted Matroska recordings. Sources are never edited.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use ct_model::Time;
use ffmpeg_next::{self as ffmpeg, codec, encoder, format, media};

use crate::{MediaError, Result};

#[derive(Debug, Clone, PartialEq)]
pub struct RepairedStream {
    pub index: usize,
    pub packets: u64,
    pub end: Option<Time>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RepairReport {
    pub streams: Vec<RepairedStream>,
    pub interrupted: bool,
}

/// Creates a new private staging file. An existing destination is always refused.
/// Complete packets before a damaged tail are retained; no timestamp rebasing changes
/// the relationship between screen, camera and audio streams.
pub fn repair_recording(
    source: &Path,
    destination: &Path,
    cancel: &AtomicBool,
) -> Result<RepairReport> {
    check_cancel(cancel)?;
    let reserved = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)?;
    drop(reserved);
    let result = repair(source, destination, cancel);
    if result.is_err() {
        // Only the newly reserved staging file belongs to this operation.
        let _ = std::fs::remove_file(destination);
    }
    result
}

fn repair(source: &Path, destination: &Path, cancel: &AtomicBool) -> Result<RepairReport> {
    crate::init();
    let mut input = crate::restricted_input::open(source)?;
    if input.nb_streams() > 16 {
        return Err(MediaError::Unsupported(
            "recording has more than 16 streams".into(),
        ));
    }
    let mut output = format::output_as(destination, "matroska")?;
    let mut mapping = vec![None; input.nb_streams() as usize];
    let mut bases = vec![ffmpeg::Rational(0, 1); mapping.len()];
    let mut report = RepairReport {
        streams: Vec::new(),
        interrupted: false,
    };
    let mut video = Vec::new();
    for stream in input.streams() {
        let kind = stream.parameters().medium();
        if !matches!(kind, media::Type::Video | media::Type::Audio) {
            continue;
        }
        let mut target = output.add_stream(encoder::find(codec::Id::None))?;
        target.set_parameters(stream.parameters());
        target.set_metadata(stream.metadata().to_owned());
        target.set_time_base(stream.time_base());
        target.set_rate(stream.rate());
        target.set_avg_frame_rate(stream.avg_frame_rate());
        // SAFETY: the newly created stream owns these parameters, and codec tags
        // are container-specific; Matroska chooses its tag from the copied codec.
        unsafe {
            (*target.parameters().as_mut_ptr()).codec_tag = 0;
        }
        let index = target.index();
        mapping[stream.index()] = Some(index);
        bases[stream.index()] = stream.time_base();
        report.streams.push(RepairedStream {
            index,
            packets: 0,
            end: None,
        });
        if kind == media::Type::Video {
            video.push(index);
        }
    }
    if video.is_empty() {
        return Err(MediaError::NoStream("video"));
    }
    output.set_metadata(input.metadata().to_owned());
    output.write_header()?;
    loop {
        check_cancel(cancel)?;
        let mut packet = ffmpeg::Packet::empty();
        match packet.read(&mut input) {
            Ok(()) => {}
            Err(ffmpeg::Error::Eof) => break,
            Err(_) => {
                report.interrupted = true;
                break;
            }
        }
        if packet.is_corrupt() {
            report.interrupted = true;
            break;
        }
        let source_index = packet.stream();
        let Some(index) = mapping.get(source_index).copied().flatten() else {
            continue;
        };
        let target_base = output.stream(index).expect("mapped stream").time_base();
        packet.rescale_ts(bases[source_index], target_base);
        let end = packet.pts().or(packet.dts()).map(|start| {
            Time::from_rational(
                start.saturating_add(packet.duration().max(0)),
                i64::from(target_base.numerator()),
                i64::from(target_base.denominator()),
            )
        });
        packet.set_stream(index);
        packet.set_position(-1);
        packet.write_interleaved(&mut output)?;
        let progress = &mut report.streams[index];
        progress.packets += 1;
        if let Some(end) = end {
            progress.end = Some(progress.end.map_or(end, |old| old.max(end)));
        }
    }
    if !video.iter().any(|index| report.streams[*index].packets > 0) {
        return Err(MediaError::Unsupported(
            "recording contains no video packets".into(),
        ));
    }
    output.write_trailer()?;
    drop(output);
    check_cancel(cancel)?;
    std::fs::OpenOptions::new()
        .write(true)
        .open(destination)?
        .sync_all()?;
    Ok(report)
}

fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(MediaError::Cancelled)
    } else {
        Ok(())
    }
}
