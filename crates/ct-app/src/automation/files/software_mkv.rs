//! Fixed ordinary software H.264/AAC Matroska export of the complete ROOT.
use super::{Code, Failure, video_clock};
use crate::{
    export_delivery::{self, Delivery, PreparedExport},
    export_presets::{ExportOptions, Format},
};
use ct_engine::captions::CaptionExport;
use ct_model::{Project, Time};
use std::path::PathBuf;

fn invalid(message: &str) -> Failure {
    Failure::new(Code::InvalidEdit, message)
}
pub(super) fn build(project: &Project, path: PathBuf) -> Result<PreparedExport, Failure> {
    // Inspect checked saved ROOT end before the legacy builder/frame-count path.
    let end = video_clock::positive_root_end(project)?;
    let options = ExportOptions {
        format: Format::MkvH264,
        hardware: false,
        exact_size: Some(project.settings.canvas),
        frame_rate: Some(project.settings.frame_rate),
        range: Some((Time::ZERO, end)),
        captions: CaptionExport::BurnIn,
        chapters: true,
        ..Default::default()
    };
    // Ordinary preset/validation owns codec, quality, source checks and native
    // padding/timestamps. The API does not retime, rescale or select resources.
    let prepared = export_delivery::build(
        project,
        &options,
        Delivery::File,
        path,
        "",
        ct_i18n::language(),
    )
    .map_err(|_| invalid("project cannot be exported with the granted software MKV preset"))?;
    video_clock::check(prepared.render_job())?;
    Ok(prepared)
}

#[cfg(test)]
#[path = "software_mkv/tests.rs"]
mod tests;
