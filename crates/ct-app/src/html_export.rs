//! Offline HTML5 delivery; its ZIP is never passed to a media encoder.
use std::{fmt, io, path::PathBuf};

use ct_engine::{captions::CaptionExport, export::ExportJob};
use ct_i18n::Language;
use ct_media::Container;
use ct_model::Project;

use crate::export_presets::{AudioCodec, ExportOptions, ValidationError, VideoCodec};

mod archive;
mod captions;
mod document;
mod publish;
mod scorm;
pub(crate) mod scorm_controls;
mod training;
pub use publish::export_new_file;
pub(crate) use publish::export_with_renderer;

pub const MAX_MARKERS: usize = 10_000;
pub const MAX_MARKER_BYTES: usize = 1024 * 1024;
pub const MAX_TITLE_BYTES: usize = 64 * 1024;
pub const MAX_DOCUMENT_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_VIDEO_BYTES: u64 = 256 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageProfile {
    Html5,
    Scorm12,
}

#[derive(Debug, Clone)]
pub struct HtmlJob {
    profile: PackageProfile,
    video: ExportJob,
    destination: PathBuf,
    title: String,
    language: Language,
    /// Approved SCORM control files; `None` for HTML and while the slot is empty.
    scorm_controls: Option<std::sync::Arc<scorm_controls::Controls>>,
}

impl HtmlJob {
    /// Description only: the publisher installs an owned MP4 path before render.
    pub(crate) fn render_job(&self) -> &ExportJob {
        &self.video
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Progress {
    Rendering(ct_engine::export::Progress),
    Packaging {
        completed_bytes: u64,
        total_bytes: u64,
    },
    Publishing,
}

#[derive(Debug)]
pub enum HtmlError {
    Validation(ValidationError),
    UnsupportedProfile,
    MetadataLimit,
    CaptionTime,
    TrainingInvalid,
    TrainingRange,
    TrainingTime,
    VideoLimit,
    ScormTitle,
    ScormSize,
    Cancelled,
    Io(io::Error),
    Zip(zip::result::ZipError),
    Render(String),
}

impl HtmlError {
    pub fn localized(&self) -> String {
        match self {
            Self::Validation(error) => error.localized(),
            Self::UnsupportedProfile => ct_i18n::tr("export-html-invalid-profile"),
            Self::MetadataLimit => ct_i18n::tr("export-html-metadata-limit"),
            Self::CaptionTime => ct_i18n::tr("export-html-caption-time"),
            Self::TrainingInvalid => ct_i18n::tr("export-html-training-invalid"),
            Self::TrainingRange => ct_i18n::tr("export-html-training-range"),
            Self::TrainingTime => ct_i18n::tr("export-html-training-time"),
            Self::VideoLimit => ct_i18n::tr("export-html-file-limit"),
            Self::ScormTitle => ct_i18n::tr("export-scorm-title"),
            Self::ScormSize => ct_i18n::tr("export-scorm-size"),
            Self::Cancelled => ct_i18n::tr("batch-cancelled"),
            Self::Io(error) => error.to_string(),
            Self::Zip(error) => error.to_string(),
            Self::Render(error) => error.clone(),
        }
    }
}
impl fmt::Display for HtmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.localized())
    }
}
impl std::error::Error for HtmlError {}
impl From<io::Error> for HtmlError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
impl From<zip::result::ZipError> for HtmlError {
    fn from(error: zip::result::ZipError) -> Self {
        Self::Zip(error)
    }
}
type Result<T> = std::result::Result<T, HtmlError>;

/// Captures delivery metadata and accepts only the explicitly supported profile.
/// Ordinary export and project serialization do not gain a new media container.
pub fn build_job(
    project: &Project,
    options: &ExportOptions,
    destination: PathBuf,
    title: &str,
    language: Language,
) -> Result<HtmlJob> {
    validate_options(options)?;
    if title.len() > MAX_TITLE_BYTES {
        return Err(HtmlError::MetadataLimit);
    }
    if options.captions == CaptionExport::Soft {
        captions::admit(&project.timeline)?;
    }
    if options.chapters {
        document::admit(&project.timeline)?;
    }
    crate::export_presets::validate_destination(project, None, &destination)
        .map_err(HtmlError::Validation)?;
    let mut video = crate::export_presets::build_job(project, options, destination.clone())
        .map_err(HtmlError::Validation)?;
    training::collect(project, video.range)?;
    video.mux.fast_start = true;
    Ok(HtmlJob {
        profile: PackageProfile::Html5,
        video,
        destination,
        title: title.to_owned(),
        language,
        scorm_controls: None,
    })
}

/// The SCORM delivery shares the renderer and publication transaction with HTML.
/// Control schemas are bundled only once approved files fill `scorm_controls`.
pub fn build_scorm12_job(
    project: &Project,
    options: &ExportOptions,
    destination: PathBuf,
    title: &str,
    language: Language,
) -> Result<HtmlJob> {
    scorm::validate_title(title)?;
    let mut job = build_job(project, options, destination, title, language)?;
    job.profile = PackageProfile::Scorm12;
    job.scorm_controls = scorm_controls::installed();
    Ok(job)
}

/// Cheap profile check for dialog paint; complete metadata admission happens at
/// the explicit export boundary, not once per UI pass.
pub(crate) fn validate_options(options: &ExportOptions) -> Result<()> {
    let encoding = options.encoding();
    if encoding.container != Container::Mp4
        || encoding.video != Some(VideoCodec::H264)
        || !matches!(encoding.audio, None | Some(AudioCodec::Aac))
        || !matches!(
            options.captions,
            CaptionExport::Off | CaptionExport::BurnIn | CaptionExport::Soft
        )
    {
        return Err(HtmlError::UnsupportedProfile);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
