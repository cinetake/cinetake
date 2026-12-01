//! Host-approved whole-root exports using the ordinary software video presets.
use super::{Code, ExportGrantProfile, Failure, video_clock};
use crate::{
    export_delivery::{self, Delivery, PreparedExport},
    export_presets::{ExportOptions, Format},
};
use ct_engine::captions::CaptionExport;
use ct_model::{Project, Time};
use std::path::PathBuf;

pub(in crate::automation) const PROFILES: [(ExportGrantProfile, Format); 3] = [
    (ExportGrantProfile::SoftwareHevc, Format::Mp4Hevc),
    (ExportGrantProfile::SoftwareAv1, Format::Mp4Av1),
    (ExportGrantProfile::SoftwareProres, Format::MovProRes),
];

pub(super) fn format(profile: ExportGrantProfile) -> Result<Format, Failure> {
    PROFILES
        .into_iter()
        .find_map(|(candidate, format)| (candidate == profile).then_some(format))
        .ok_or_else(|| {
            Failure::new(
                Code::InvalidRequest,
                "choose a supported fixed video preset",
            )
        })
}

pub(super) fn build(
    project: &Project,
    path: PathBuf,
    profile: ExportGrantProfile,
) -> Result<PreparedExport, Failure> {
    let format = format(profile)?;
    let end = video_clock::positive_root_end(project)?;
    let options = ExportOptions {
        format,
        hardware: false,
        exact_size: Some(project.settings.canvas),
        frame_rate: Some(project.settings.frame_rate),
        range: Some((Time::ZERO, end)),
        captions: CaptionExport::BurnIn,
        chapters: true,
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
            "project cannot be exported with the granted video preset",
        )
    })?;
    video_clock::check(prepared.render_job())?;
    Ok(prepared)
}
