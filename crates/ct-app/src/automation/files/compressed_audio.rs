//! Fixed ordinary whole-root AAC/M4A and MP3 plans through the shared exporter.
use super::{Code, ExportGrantProfile, Failure};
use crate::{
    automation::{protocol::TimelineEndInfo, session::timeline_end},
    export_delivery::{self, Delivery, PreparedExport},
    export_presets::{ExportOptions, Format},
};
use ct_engine::captions::CaptionExport;
use ct_model::{FrameRate, Project, Time, time::TICKS_PER_SECOND};
use std::path::PathBuf;

const RATE: u128 = 48_000;
// Four MPEG1 Layer III frames conservatively cover writer tail, LAME delay /
// flush padding and decoder delay, and exceed ordinary native AAC padding too.
// This is a finite profile admission margin, not a decoded-length guarantee.
const CODEC_RESERVE: u128 = 4 * 1152;
const MP3_FRAME: u128 = 1152;
// 144 * 256000 / 48000 = 768; allow an additional frame padding byte.
const MP3_FRAME_BYTES: u128 = 769;

fn invalid(message: &str) -> Failure {
    Failure::new(Code::InvalidEdit, message)
}
fn limited(message: &str) -> Failure {
    Failure::new(Code::ResourceLimit, message)
}
fn checked_frames(end: Time, profile: ExportGrantProfile) -> Result<u64, Failure> {
    let ticks = u128::try_from(end.ticks())
        .ok()
        .filter(|ticks| *ticks > 0)
        .ok_or_else(|| invalid("compressed audio requires a positive root span"))?;
    let numerator = ticks
        .checked_mul(RATE)
        .ok_or_else(|| invalid("compressed audio sample count overflows"))?;
    let tps = TICKS_PER_SECOND as u128;
    let emitted = numerator / tps;
    if emitted == 0 {
        return Err(invalid("root span emits no whole audio sample frame"));
    }
    // Shared export_audio requests floor samples. Ceil is only an upper bound;
    // never change that clock to the unused job FPS or to codec frame sizes.
    let bounded = numerator
        .checked_add(tps - 1)
        .map(|value| value / tps)
        .and_then(|ceiling| ceiling.checked_add(CODEC_RESERVE))
        .ok_or_else(|| limited("compressed audio sample bound overflows"))?;
    if bounded > u128::from(u32::MAX) {
        return Err(limited(
            "compressed audio exceeds the fixed sample-count profile limit",
        ));
    }
    if profile == ExportGrantProfile::AudioMp3 {
        // The ordinary MP3 muxer's Xing byte accumulator is signed int32.
        // Count rounded audio packets and one Xing frame before any worker.
        let bytes = bounded
            .checked_add(MP3_FRAME - 1)
            .map(|value| value / MP3_FRAME)
            .and_then(|frames| frames.checked_add(1))
            .and_then(|frames| frames.checked_mul(MP3_FRAME_BYTES))
            .ok_or_else(|| limited("MP3 metadata byte bound overflows"))?;
        if bytes >= i32::MAX as u128 {
            return Err(limited("MP3 exceeds the fixed Xing metadata profile limit"));
        }
    }
    u64::try_from(emitted).map_err(|_| invalid("compressed audio count is unrepresentable"))
}
pub(super) fn build(
    project: &Project,
    path: PathBuf,
    profile: ExportGrantProfile,
) -> Result<PreparedExport, Failure> {
    let format = match profile {
        ExportGrantProfile::AudioM4a => Format::AudioM4a,
        ExportGrantProfile::AudioMp3 => Format::AudioMp3,
        _ => return Err(invalid("not a fixed compressed audio profile")),
    };
    let end = match timeline_end::inspect(&project.timeline) {
        TimelineEndInfo::Known { time } if time.0 > 0 => Time(time.0),
        _ => {
            return Err(invalid(
                "compressed audio requires a positive representable root end",
            ));
        }
    };
    checked_frames(end, profile)?;
    // Valid inert video fields satisfy the ordinary builder without altering
    // the captured Project. Audio mixing/timing does not use size or FPS.
    let options = ExportOptions {
        format,
        hardware: false,
        range: Some((Time::ZERO, end)),
        exact_size: Some([2, 2]),
        frame_rate: Some(FrameRate::FPS_30),
        chapters: false,
        captions: CaptionExport::Off,
        ..Default::default()
    };
    export_delivery::build(
        project,
        &options,
        Delivery::File,
        path,
        "",
        ct_i18n::language(),
    )
    .map_err(|_| invalid("project cannot be exported with the fixed compressed audio preset"))
}

#[cfg(test)]
#[path = "compressed_audio/tests.rs"]
mod tests;
