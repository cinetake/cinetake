//! The existing SCORM 1.2 Preview delivery; no XML resources are acquired here.
use crate::export_delivery::{self, Delivery, PreparedExport};
use ct_model::Project;
use std::path::PathBuf;

pub(super) fn build(
    project: &Project,
    path: PathBuf,
    title: &str,
    language: ct_i18n::Language,
) -> Result<PreparedExport, String> {
    export_delivery::build(
        project,
        &super::html::options(project),
        Delivery::Scorm12,
        path,
        title,
        language,
    )
}
