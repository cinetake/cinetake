//! Output delivery is separate from the codec/container job and project model.

use std::{path::PathBuf, sync::atomic::AtomicBool};

use ct_engine::export::ExportJob;
use ct_i18n::Language;
use ct_model::Project;

use crate::{export_presets::ExportOptions, html_export};

pub use html_export::Progress;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Delivery {
    #[default]
    File,
    Html5,
    Scorm12,
}

impl Delivery {
    pub const ALL: [Self; 3] = [Self::File, Self::Html5, Self::Scorm12];

    pub fn label(self) -> &'static str {
        match self {
            Self::File => "export-delivery-file",
            Self::Html5 => "export-delivery-html",
            Self::Scorm12 => "export-delivery-scorm12",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Html5 => "html",
            Self::Scorm12 => "scorm12",
        }
    }

    pub fn is_web_package(self) -> bool {
        matches!(self, Self::Html5 | Self::Scorm12)
    }

    pub fn from_id(value: &str) -> Option<Self> {
        match value {
            "file" => Some(Self::File),
            "html" => Some(Self::Html5),
            "scorm12" => Some(Self::Scorm12),
            _ => None,
        }
    }

    pub fn extension(self, options: &ExportOptions) -> &'static str {
        match self {
            Self::File => options.extension(),
            Self::Html5 | Self::Scorm12 => "zip",
        }
    }
}

/// Validate the dialog without collecting chapters or building an HTML document.
/// The full immutable package plan is constructed only after explicit Export.
pub fn validate_render_job(
    project: &Project,
    options: &ExportOptions,
    delivery: Delivery,
    path: PathBuf,
) -> Result<ExportJob, String> {
    if delivery.is_web_package() {
        html_export::validate_options(options).map_err(|error| error.localized())?;
        if path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_none_or(|extension| !extension.eq_ignore_ascii_case("zip"))
        {
            return Err(ct_i18n::tr("export-html-zip-required"));
        }
    }
    let mut job = crate::export_presets::build_job(project, options, path)
        .map_err(|error| error.localized())?;
    if delivery.is_web_package() {
        job.mux.fast_start = true;
    }
    Ok(job)
}

pub enum PreparedExport {
    File(ExportJob),
    Html5(html_export::HtmlJob),
}

impl PreparedExport {
    /// Rendering description only: a package's path is not an encoder output.
    pub fn render_job(&self) -> &ExportJob {
        match self {
            Self::File(job) => job,
            Self::Html5(job) => job.render_job(),
        }
    }
}

pub fn build(
    project: &Project,
    options: &ExportOptions,
    delivery: Delivery,
    path: PathBuf,
    title: &str,
    language: Language,
) -> Result<PreparedExport, String> {
    let render_job = validate_render_job(project, options, delivery, path.clone())?;
    match delivery {
        Delivery::File => Ok(PreparedExport::File(render_job)),
        Delivery::Html5 => html_export::build_job(project, options, path, title, language)
            .map(PreparedExport::Html5)
            .map_err(|error| error.localized()),
        Delivery::Scorm12 => {
            html_export::build_scorm12_job(project, options, path, title, language)
                .map(PreparedExport::Html5)
                .map_err(|error| error.localized())
        }
    }
}

/// Runs `prepared`. A file export uses `background_masks` for clips that remove
/// their background; HTML5 packages have none, so such a clip refuses them.
pub fn run(
    project: &Project,
    prepared: &PreparedExport,
    background_masks: &ct_engine::background_masks::BackgroundMasks,
    cancel: &AtomicBool,
    mut progress: impl FnMut(Progress),
) -> Result<(), String> {
    match prepared {
        PreparedExport::File(job) => crate::export_presets::export_new_file_with_masks(
            project,
            job,
            background_masks,
            cancel,
            |value| progress(Progress::Rendering(value)),
        ),
        PreparedExport::Html5(job) => html_export::export_new_file(project, job, cancel, progress)
            .map_err(|error| error.localized()),
    }
}
