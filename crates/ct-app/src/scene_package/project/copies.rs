//! The editing copies, the first time the editor's own process opens them.
//!
//! A copy was written by a process that read untrusted media. Before it becomes a
//! medium of a project it is opened here, only as what a copy can be (Matroska with
//! FFV1 or with 32-bit float PCM, nothing else), and compared with what the launcher
//! asked for and the manifest declares. A difference is SBX-005.
//!
//! This function is given the copies and never the staged package: it has no path
//! of a file the package brought, so the editor's process cannot open one here.

use super::{
    Format, Issue, Manifest, Report,
    adapter::Source,
    confined::{CheckedMedium, Copy},
};
use ct_media::editing_copy::{self, DECODERS, DEMUXERS};
use ct_model::Time;
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

const FLICKS: i128 = 705_600_000;

fn differs(medium: &str, what: impl std::fmt::Display) -> Report {
    let said = Issue::error(
        "SBX-005",
        "",
        format!("The editing copy of {medium} is not what was asked for: {what}."),
    );
    Report::blocked(said.with([medium]))
}

/// Opens every copy the plan uses (the picture of a video medium, the sound of an
/// audio medium) under the allowlist and compares it with the declaration. Returns
/// the copies as sources of a project, their paths still inside `copies`.
pub fn verify(
    copies: &Path,
    checked: &[CheckedMedium],
    manifest: &Manifest,
    cancel: &AtomicBool,
) -> Result<Vec<Source>, Report> {
    let mut sources = Vec::new();
    for medium in &manifest.media {
        if cancel.load(Ordering::Acquire) {
            return Err(Report::blocked(Issue::refusal(
                "CANCELLED",
                "",
                "Import cancelled",
            )));
        }
        let wrong = |what: String| differs(&medium.id, what);
        let found = checked
            .iter()
            .find(|found| found.id == medium.id)
            .ok_or_else(|| wrong("it was not checked".into()))?;
        let video = matches!(medium.format, Format::Video { .. });
        let copy = found
            .copies
            .iter()
            .find(|copy| copy.video == video && copy.stream == 0)
            .ok_or_else(|| wrong("there is none".into()))?;
        let path = copies.join(&copy.file);
        let plain = std::fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_file());
        if !plain || Path::new(&copy.file).components().count() != 1 {
            return Err(wrong(
                "it is not a plain file of the copies directory".into(),
            ));
        }
        // The name is what keeps every later open of the copy to the same two
        // decoders (`ct_media::editing_copy`); here they are named once more.
        if !editing_copy::named(&path) {
            return Err(wrong("it is not named as an editing copy".into()));
        }
        let (info, extents) =
            ct_media::restricted_input::with_input_allowlist(DEMUXERS, DECODERS, || {
                let info = ct_media::probe(&path)?;
                Ok::<_, ct_media::MediaError>((info, ct_media::stream_extents(&path)?))
            })
            .map_err(|error| wrong(format!("it does not open as an editing copy ({error})")))?;
        if info.container != "matroska,webm" {
            return Err(wrong(format!("its container is {}", info.container)));
        }
        let duration = match &medium.format {
            Format::Video {
                width,
                height,
                frame_rate,
                ..
            } => {
                let ([picture], []) = (info.video.as_slice(), info.audio.as_slice()) else {
                    return Err(wrong("it does not hold exactly one picture stream".into()));
                };
                if picture.codec != "ffv1" || (picture.width, picture.height) != (*width, *height) {
                    return Err(wrong(format!(
                        "it holds {} at {}x{}",
                        picture.codec, picture.width, picture.height
                    )));
                }
                // The rate a container states is a rounded one; a thousandth apart
                // is another rate.
                let Some(stated) = picture.frame_rate else {
                    return Err(wrong("it states no frame rate".into()));
                };
                let (a, b) = (
                    i128::from(stated.num) * i128::from(frame_rate.den),
                    i128::from(frame_rate.num) * i128::from(stated.den.max(1)),
                );
                if (a - b).abs() * 1000 > b {
                    return Err(wrong(format!("it runs at {}/{}", stated.num, stated.den)));
                }
                let frames = packets(&extents, picture.index).0;
                counted(copy, frames, found.measured.video.first().map(|v| v.frames))
                    .map_err(wrong)?;
                i128::from(frames) * FLICKS * i128::from(frame_rate.den)
                    / i128::from(frame_rate.num.max(1))
            }
            Format::Audio(format) => {
                let ([], [sound]) = (info.video.as_slice(), info.audio.as_slice()) else {
                    return Err(wrong("it does not hold exactly one sound stream".into()));
                };
                if sound.codec != "pcm_f32le"
                    || sound.sample_rate != format.sample_rate
                    || sound.channels != u16::from(format.channels)
                {
                    return Err(wrong(format!(
                        "it holds {} at {} Hz with {} channels",
                        sound.codec, sound.sample_rate, sound.channels
                    )));
                }
                // Four bytes a sample, one sample a channel.
                let frame = 4 * u64::from(sound.channels.max(1));
                let bytes = packets(&extents, sound.index).1;
                if !bytes.is_multiple_of(frame) {
                    return Err(wrong("its samples do not end with a whole frame".into()));
                }
                let samples = bytes / frame;
                counted(
                    copy,
                    samples,
                    found.measured.audio.first().map(|a| a.samples),
                )
                .map_err(wrong)?;
                i128::from(samples) * FLICKS / i128::from(format.sample_rate.max(1))
            }
        };
        sources.push(Source {
            media_id: medium.id.clone(),
            name: medium.name.clone().unwrap_or_else(|| medium.id.clone()),
            path,
            info,
            duration: i64::try_from(duration)
                .map(Time::from_ticks)
                .map_err(|_| wrong("it is longer than the editor can hold".into()))?,
        });
    }
    Ok(sources)
}

/// The packets and bytes of one stream.
fn packets(extents: &[ct_media::StreamExtent], index: usize) -> (u64, u64) {
    let found = extents.iter().find(|extent| extent.index == index);
    found.map_or((0, 0), |extent| (extent.packets, extent.bytes))
}

/// The copy holds what the launcher was told, and that is what was measured in
/// the package's own file.
fn counted(copy: &Copy, held: u64, measured: Option<u64>) -> Result<(), String> {
    if held == 0 || held != copy.units || measured != Some(held) {
        return Err(format!(
            "it holds {held} frames or samples, {} were reported and {measured:?} measured",
            copy.units
        ));
    }
    Ok(())
}
