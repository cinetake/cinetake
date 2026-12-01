//! One fixed whole-root PCM16 WAV profile through the existing shared exporter.
use super::{Code, Failure};
use crate::{
    automation::{protocol::TimelineEndInfo, session::timeline_end},
    export_delivery::{self, Delivery, PreparedExport},
    export_presets::{ExportOptions, Format},
};
use ct_engine::captions::CaptionExport;
use ct_model::{FrameRate, Project, Time, time::TICKS_PER_SECOND};
use std::path::PathBuf;

const RATE: u128 = 48_000;
const BYTES_PER_FRAME: u128 = 4; // PCM16 stereo.
const RIFF_RESERVE: u128 = 1024 * 1024;

fn invalid(message: &str) -> Failure {
    Failure::new(Code::InvalidEdit, message)
}
pub(super) fn admit(project: &Project) -> Result<Time, Failure> {
    let end = match timeline_end::inspect(&project.timeline) {
        TimelineEndInfo::Known { time } if time.0 > 0 => Time(time.0),
        _ => {
            return Err(invalid(
                "WAV requires a positive representable root timeline end",
            ));
        }
    };
    checked_frames(end)?;
    Ok(end)
}
fn checked_frames(end: Time) -> Result<u64, Failure> {
    let ticks = u128::try_from(end.ticks())
        .ok()
        .filter(|ticks| *ticks > 0)
        .ok_or_else(|| invalid("WAV requires a positive root span"))?;
    let numerator = ticks
        .checked_mul(RATE)
        .ok_or_else(|| invalid("WAV sample count overflows"))?;
    let tps = TICKS_PER_SECOND as u128;
    let emitted = numerator / tps;
    if emitted == 0 {
        return Err(invalid("WAV root span emits no whole audio sample frame"));
    }
    // The existing shared exporter emits floor samples, independently of FPS.
    // Ceil is a conservative bound only; never round/change its audio clock.
    let ceiling = numerator
        .checked_add(tps - 1)
        .map(|value| value / tps)
        .ok_or_else(|| invalid("WAV sample bound overflows"))?;
    let bounded_bytes = ceiling
        .checked_mul(BYTES_PER_FRAME)
        .and_then(|bytes| bytes.checked_add(RIFF_RESERVE))
        .ok_or_else(|| invalid("WAV RIFF byte bound overflows"))?;
    if bounded_bytes >= u128::from(u32::MAX) {
        return Err(Failure::new(
            Code::ResourceLimit,
            "WAV PCM data plus reserved headers exceeds the fixed RIFF profile limit",
        ));
    }
    u64::try_from(emitted).map_err(|_| invalid("WAV sample count is unrepresentable"))
}
pub(super) fn build(project: &Project, path: PathBuf) -> Result<PreparedExport, Failure> {
    let end = admit(project)?;
    // Audio-only export never uses these inert video fields for mixing/timing.
    // Supplying valid constants avoids irrelevant canvas/FPS constraints in the
    // ordinary builder, while retaining all shared source/destination/codec checks.
    let options = ExportOptions {
        format: Format::AudioWav,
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
    .map_err(|_| invalid("project cannot be exported with the fixed audio WAV preset"))
}

#[cfg(test)]
#[path = "audio_wav/tests.rs"]
mod tests;
