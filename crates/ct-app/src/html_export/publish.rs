//! Same-filesystem staging is published only after complete render, ZIP and sync.
use super::*;
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
use tempfile::NamedTempFile;

pub(super) fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(HtmlError::Cancelled)
    } else {
        Ok(())
    }
}

pub fn export_new_file(
    project: &Project,
    job: &HtmlJob,
    cancel: &AtomicBool,
    mut progress: impl FnMut(Progress),
) -> Result<()> {
    export_with_renderer(
        project,
        job,
        cancel,
        &mut progress,
        |project, video, cancel, progress| match crate::export_presets::export_new_file(
            project, video, cancel, progress,
        ) {
            Ok(()) => Ok(()),
            Err(error) => {
                check_cancel(cancel)?;
                Err(HtmlError::Render(error))
            }
        },
    )
}

/// A queue supplies its existing native renderer and GPU owner. Publication,
/// metadata capture and cancellation still use the same HTML transaction.
pub(crate) fn export_with_renderer(
    project: &Project,
    job: &HtmlJob,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
    render: impl FnOnce(
        &Project,
        &ExportJob,
        &AtomicBool,
        &mut dyn FnMut(ct_engine::export::Progress),
    ) -> Result<()>,
) -> Result<()> {
    run_using(
        project,
        job,
        cancel,
        progress,
        render,
        |target, documents, video, cancel, progress| {
            archive::write(target, documents, video, cancel, progress)
        },
    )
}

pub(super) fn run_using(
    project: &Project,
    job: &HtmlJob,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
    render: impl FnOnce(
        &Project,
        &ExportJob,
        &AtomicBool,
        &mut dyn FnMut(ct_engine::export::Progress),
    ) -> Result<()>,
    pack: impl FnOnce(
        &mut NamedTempFile,
        &document::Documents,
        &Path,
        &AtomicBool,
        &mut dyn FnMut(Progress),
    ) -> Result<()>,
) -> Result<()> {
    check_cancel(cancel)?;
    crate::export_presets::validate_destination(project, None, &job.destination)
        .map_err(HtmlError::Validation)?;
    ct_engine::export::validate_visual_audio_sources(project)
        .map_err(|error| HtmlError::Render(crate::export_presets::localized_export_error(error)))?;
    let mut documents = document::build(project, job)?;
    check_cancel(cancel)?;
    let parent = job
        .destination
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent)?;
    let directory = tempfile::Builder::new()
        .prefix(".ct-html-video-")
        .tempdir_in(parent)?;
    let mut video = job.video.clone();
    video.path = directory.path().join("video.mp4");
    if video.captions == CaptionExport::Soft {
        video.captions = CaptionExport::Off;
    }
    render(project, &video, cancel, &mut |value| {
        progress(Progress::Rendering(value))
    })?;
    check_cancel(cancel)?;
    scorm::finalize(&mut documents, &video.path, cancel)?;
    let mut staging = tempfile::Builder::new()
        .prefix(".ct-html-")
        .suffix(".zip")
        .tempfile_in(parent)?;
    pack(&mut staging, &documents, &video.path, cancel, progress)?;
    staging.as_file().sync_all()?;
    progress(Progress::Publishing);
    check_cancel(cancel)?;
    staging
        .persist_noclobber(&job.destination)
        .map_err(|error| {
            if error.error.kind() == io::ErrorKind::AlreadyExists {
                HtmlError::Validation(ValidationError::Exists(job.destination.clone()))
            } else {
                HtmlError::Io(error.error)
            }
        })?;
    Ok(())
}
