//! Host-approved fixed native FLAC delivery through the ordinary audio exporter.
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
// RFC 9639 section 8.2: STREAMINFO stores a 36-bit interchannel sample count.
// Keep even the ceiling representable; zero/unknown-length streams are not this
// profile. This is a sample bound, independent of compression or output bytes.
const MAX_FRAMES: u128 = (1_u128 << 36) - 1;

fn invalid(message: &str) -> Failure {
    Failure::new(Code::InvalidEdit, message)
}
pub(super) fn admit(project: &Project) -> Result<Time, Failure> {
    let end = match timeline_end::inspect(&project.timeline) {
        TimelineEndInfo::Known { time } if time.0 > 0 => Time(time.0),
        _ => {
            return Err(invalid(
                "FLAC requires a positive representable root timeline end",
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
        .ok_or_else(|| invalid("FLAC requires a positive root timeline end"))?;
    let numerator = ticks
        .checked_mul(RATE)
        .ok_or_else(|| invalid("FLAC sample count is unrepresentable"))?;
    let tps = TICKS_PER_SECOND as u128;
    // Match export_audio's floor clock, never the video's frame clock.
    let emitted = numerator / tps;
    if emitted == 0 {
        return Err(invalid("FLAC range contains no whole audio sample frame"));
    }
    let ceiling = numerator
        .checked_add(tps - 1)
        .ok_or_else(|| invalid("FLAC sample count is unrepresentable"))?
        / tps;
    if ceiling > MAX_FRAMES {
        return Err(Failure::new(
            Code::ResourceLimit,
            "FLAC fixed profile exceeds its 36-bit sample-count bound",
        ));
    }
    u64::try_from(emitted).map_err(|_| invalid("FLAC sample count is unrepresentable"))
}
pub(super) fn build(project: &Project, path: PathBuf) -> Result<PreparedExport, Failure> {
    let end = admit(project)?;
    let options = ExportOptions {
        format: Format::AudioFlac,
        hardware: false,
        range: Some((Time::ZERO, end)),
        // Audio-only planning still validates these unused video fields. They do
        // not change the Project, source validation, mixer or sample clock.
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
    .map_err(|_| invalid("project cannot be exported with the granted FLAC preset"))
}

#[cfg(test)]
#[path = "audio_flac/tests.rs"]
mod tests;
