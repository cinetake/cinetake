//! Publish a successful single/CLI export without clobbering any existing file.

use super::validate_destination;
use ct_engine::export::{ExportJob, Progress};
use ct_model::Project;
use std::{
    fs::{File, OpenOptions},
    io,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
use tempfile::TempPath;

pub fn export_new_file(
    project: &Project,
    job: &ExportJob,
    cancel: &AtomicBool,
    progress: impl FnMut(Progress),
) -> Result<(), String> {
    export_new_file_with_masks(
        project,
        job,
        &ct_engine::background_masks::BackgroundMasks::none(),
        cancel,
        progress,
    )
}

/// [`export_new_file`] with the masks of clips that remove their background; a
/// visible clip without its mask refuses the export.
pub fn export_new_file_with_masks(
    project: &Project,
    job: &ExportJob,
    background_masks: &ct_engine::background_masks::BackgroundMasks,
    cancel: &AtomicBool,
    progress: impl FnMut(Progress),
) -> Result<(), String> {
    validate_destination(project, None, &job.path).map_err(|e| e.localized())?;
    if cancel.load(Ordering::Relaxed) {
        return Err(ct_i18n::tr("batch-cancelled"));
    }
    if !matches!(job.kind, ct_engine::export::ExportKind::Audio(_)) {
        ct_engine::export::validate_visual_audio_sources(project)
            .map_err(localized_export_error)?;
    }
    let parent = job
        .path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let extension = job
        .path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("tmp");
    let staging = tempfile::Builder::new()
        .prefix(".ct-export-")
        .suffix(&format!(".{extension}"))
        .tempfile_in(parent)
        .map_err(|e| e.to_string())?
        .into_temp_path();
    let mut staged = job.clone();
    staged.path = staging.to_path_buf();
    ct_engine::export::export_with_background_masks(
        project,
        &staged,
        None,
        cancel,
        None,
        background_masks,
        progress,
    )
    .map_err(localized_export_error)?;
    flush_and_publish(staging, &job.path, cancel, File::sync_all)
}

fn flush_and_publish(
    staging: TempPath,
    destination: &Path,
    cancel: &AtomicBool,
    flush: impl FnOnce(&File) -> io::Result<()>,
) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        return Err(ct_i18n::tr("batch-cancelled"));
    }
    OpenOptions::new()
        .write(true)
        .open(&staging)
        .and_then(|file| flush(&file))
        .map_err(|e| e.to_string())?;
    // The flush can block. Recheck before committing the staged file.
    if cancel.load(Ordering::Relaxed) {
        return Err(ct_i18n::tr("batch-cancelled"));
    }
    staging
        .persist_noclobber(destination)
        .map_err(|e| e.error.to_string())?;
    Ok(())
}

/// New level-analysis failures share the preview's localized recovery message.
pub(crate) fn localized_export_error(error: ct_engine::export::ExportError) -> String {
    use ct_engine::{audio_levels::LevelError, export::ExportError};
    match error {
        ExportError::Cancelled => ct_i18n::tr("batch-cancelled"),
        ExportError::AudioSourceUnavailable => ct_i18n::tr("audio-source-export-unavailable"),
        ExportError::AudioScope(
            ct_engine::audio_levels::scopes::ScopeError::InvalidLimits
            | ct_engine::audio_levels::scopes::ScopeError::SourceLimit { .. }
            | ct_engine::audio_levels::scopes::ScopeError::BudgetExceeded { .. },
        ) => ct_i18n::tr("audio-source-analysis-limit"),
        ExportError::AudioScope(_) => ct_i18n::tr("audio-source-export-unavailable"),
        ExportError::AudioLevels(LevelError::CacheLimit { .. }) => {
            ct_i18n::tr("audio-levels-limit")
        }
        ExportError::AudioLevels(_) => ct_i18n::tr("audio-levels-failed"),
        ExportError::SourceUnreadable { path, .. } => {
            ct_i18n::tr!(
                "export-source-unreadable",
                path = path.display().to_string()
            )
        }
        ExportError::BackgroundMaskUnavailable { unavailable } => ct_i18n::tr!(
            "export-background-mask-unavailable",
            path = unavailable.source.display().to_string()
        ),
        error => error.to_string(),
    }
}

#[cfg(test)]
mod audio_sources_tests;

#[cfg(test)]
mod audio_scope_tests;

#[cfg(test)]
mod background_mask_tests;

#[cfg(test)]
mod commit_tests;
