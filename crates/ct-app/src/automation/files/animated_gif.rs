//! Fixed whole-root animated GIF through the unchanged ordinary shared exporter.
use super::{Code, Failure};
use crate::{
    automation::{protocol::TimelineEndInfo, session::timeline_end},
    export_delivery::{self, Delivery, PreparedExport},
    export_presets::{ExportOptions, Format, GifBufferError, ValidationError, gif_buffer_input},
};
use ct_engine::captions::CaptionExport;
use ct_engine::export::ExportJob;
use ct_model::{Project, Time};
use std::path::PathBuf;

const MAX_BUFFER_INPUT_BYTES: u128 = 256 * 1024 * 1024;

fn over_budget() -> Failure {
    Failure::new(
        Code::ResourceLimit,
        "GIF planned frame inputs exceed the fixed256MiB RGBA-equivalent budget",
    )
}

fn checked_buffer_input(job: &ExportJob) -> Result<u64, Failure> {
    // The shared preset check, with the stricter fixed automation budget.
    gif_buffer_input(job.range, job.frame_rate, job.size, MAX_BUFFER_INPUT_BYTES).map_err(|error| {
        match error {
            GifBufferError::OverBudget => over_budget(),
            GifBufferError::Unrepresentable => {
                Failure::new(Code::InvalidEdit, "GIF frame clock is unrepresentable")
            }
        }
    })
}

pub(super) fn build(project: &Project, path: PathBuf) -> Result<PreparedExport, Failure> {
    let end = match timeline_end::inspect(&project.timeline) {
        TimelineEndInfo::Known { time } if time.0 > 0 => Time(time.0),
        _ => {
            return Err(Failure::new(
                Code::InvalidEdit,
                "GIF requires a positive representable root timeline end",
            ));
        }
    };
    let options = ExportOptions {
        format: Format::Gif,
        hardware: false,
        exact_size: Some(project.settings.canvas),
        frame_rate: Some(project.settings.frame_rate),
        range: Some((Time::ZERO, end)),
        captions: CaptionExport::BurnIn,
        chapters: false,
        ..Default::default()
    };
    // Preserve the ordinary GIF preset's FPS cap, native timing, palette and loop
    // behavior. Only requested buffered RGBA-equivalent inputs are bounded here;
    // native filter/histogram/stride/RSS/decoder/renderer costs are not bounded.
    let prepared = export_delivery::build(
        project,
        &options,
        Delivery::File,
        path.clone(),
        "",
        ct_i18n::language(),
    )
    .map_err(|_| {
        // The ordinary preset refuses GIFs above its own larger buffer budget;
        // those plans also exceed the fixed automation budget.
        if matches!(
            crate::export_presets::build_job(project, &options, path),
            Err(ValidationError::GifTooLong)
        ) {
            return over_budget();
        }
        Failure::new(
            Code::InvalidEdit,
            "project cannot be exported with the fixed animated GIF preset",
        )
    })?;
    checked_buffer_input(prepared.render_job())?;
    Ok(prepared)
}

#[cfg(test)]
#[path = "animated_gif/tests.rs"]
mod tests;
