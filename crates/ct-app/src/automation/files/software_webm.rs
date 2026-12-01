//! Existing software WebM preset with representable whole-root frame scheduling.
use super::{Code, Failure, video_clock};
use crate::{
    export_delivery::{self, Delivery, PreparedExport},
    export_presets::{ExportOptions, Format},
};
use ct_engine::captions::CaptionExport;
use ct_model::{Project, Time};
use std::path::PathBuf;

pub(super) fn build(project: &Project, path: PathBuf) -> Result<PreparedExport, Failure> {
    // Do this before the ordinary builder's eager timeline.end fallback.
    let end = video_clock::positive_root_end(project)?;
    let options = ExportOptions {
        format: Format::WebmVp9,
        hardware: false,
        exact_size: Some(project.settings.canvas),
        frame_rate: Some(project.settings.frame_rate),
        range: Some((Time::ZERO, end)),
        captions: CaptionExport::BurnIn,
        chapters: false,
        ..Default::default()
    };
    let prepared = export_delivery::build(
        project,
        &options,
        Delivery::File,
        path,
        "",
        ct_i18n::language(),
    )
    .map_err(|_| {
        Failure::new(
            Code::InvalidEdit,
            "project cannot be exported with the fixed software WebM preset",
        )
    })?;
    video_clock::check(prepared.render_job())?;
    Ok(prepared)
}

#[cfg(test)]
#[path = "software_webm/tests.rs"]
mod tests;
