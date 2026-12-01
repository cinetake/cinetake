use super::{Result, WorkspaceError};
use crate::{EditorApp, media_library::EntryStatus, project_format::FormatDraft};
use ct_model::{FrameRate, Project};
use std::path::{Path, PathBuf};

pub(super) fn ready(app: &EditorApp, clean: bool) -> Result<()> {
    if !app.doc.editor.path().is_empty() {
        return Err(WorkspaceError::NotRoot);
    }
    // Reuse established UI arbitration rather than completing a gesture, closing
    // a dialog, polling a worker or consuming deferred imports to force admission.
    crate::automation::session::mutation_ready(app).map_err(|_| WorkspaceError::Busy)?;
    if app.is_recorder_open()
        || app.media.is_busy()
        || app.media.is_settling()
        || app.media.has_pending_ready()
        || app.media.entries().iter().any(|entry| {
            entry.status == EntryStatus::Ready
                && !app
                    .root_project()
                    .media
                    .iter()
                    .any(|media| media.id == entry.id)
        })
        || !app.state.recovery.is_empty()
        || app.state.recovery_offer.is_some()
        || app
            .recording_recovery
            .as_ref()
            .is_some_and(|state| state.is_open() || state.is_busy() || state.is_settling())
        || app.state.image_sequence.is_open()
        || app.state.project_format.is_open()
        || app.state.track_settings.is_some()
        || app.state.timeline.ducking_editor.is_some()
        || app.state.proxy_batch.is_open()
        || app.state.shortcuts.open
        || app.state.markers.open
        || app.state.library.is_saving()
        || app.screenshot_tutorial.is_open()
        || app.custom_color.is_open()
        || app.automation.is_busy()
        || app.silence_review.phase() == crate::silence_review::Phase::Pending
    {
        return Err(WorkspaceError::Busy);
    }
    if clean && app.doc.is_dirty() {
        return Err(WorkspaceError::Dirty);
    }
    Ok(())
}
pub(super) fn settings(canvas: [u32; 2], fps: FrameRate, sample_rate: u32) -> Result<()> {
    FormatDraft {
        canvas,
        frame_rate: fps,
    }
    .validate()
    .map_err(|_| WorkspaceError::InvalidSettings)?;
    if !matches!(sample_rate, 44_100 | 48_000) {
        return Err(WorkspaceError::InvalidSettings);
    }
    Ok(())
}
pub(super) fn project(project: &Project) -> Result<()> {
    settings(
        project.settings.canvas,
        project.settings.frame_rate,
        project.settings.sample_rate,
    )?;
    // Use the same complete model checks as normal persistence. This is once per
    // explicit open/capture, never a per-frame reserialization check.
    project
        .timeline
        .validate()
        .map_err(|reason| WorkspaceError::Project(ct_model::ProjectError::Invalid(reason)))?;
    project
        .validate_media_references()
        .map_err(|reason| WorkspaceError::Project(ct_model::ProjectError::Invalid(reason)))?;
    project.to_json(None)?;
    Ok(())
}
pub(super) fn path_shape(path: &Path) -> Result<()> {
    if !path.is_absolute()
        || path.file_name().is_none()
        || !path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case(ct_brand::PROJECT_EXT))
    {
        return Err(WorkspaceError::InvalidPath);
    }
    Ok(())
}
pub(super) fn new_path(path: &Path) -> Result<PathBuf> {
    path_shape(path)?;
    let parent = path
        .parent()
        .ok_or(WorkspaceError::InvalidPath)?
        .canonicalize()?;
    if !parent.is_dir() {
        return Err(WorkspaceError::InvalidPath);
    }
    Ok(parent.join(path.file_name().ok_or(WorkspaceError::InvalidPath)?))
}
