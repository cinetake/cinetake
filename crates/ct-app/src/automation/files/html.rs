//! One host-approved fixed offline profile through the existing delivery builder.
use crate::{
    export_delivery::{self, Delivery, PreparedExport},
    export_presets::{ExportOptions, Format},
};
use ct_engine::captions::CaptionExport;
use ct_model::Project;
use std::path::PathBuf;

pub(super) fn options(project: &Project) -> ExportOptions {
    ExportOptions {
        hardware: false,
        format: Format::Mp4H264,
        captions: CaptionExport::Soft,
        exact_size: Some(project.settings.canvas),
        frame_rate: Some(project.settings.frame_rate),
        range: None,
        chapters: true,
        ..Default::default()
    }
}

pub(super) fn build(
    project: &Project,
    path: PathBuf,
    title: &str,
    language: ct_i18n::Language,
) -> Result<PreparedExport, String> {
    export_delivery::build(
        project,
        &options(project),
        Delivery::Html5,
        path,
        title,
        language,
    )
}
