//! Single-frame export shares the existing progress/cancellation dialog.

use std::panic::{AssertUnwindSafe, catch_unwind};

use super::*;
use ct_model::{Project, Time};

mod write;

/// The root composition and destination are fixed when the command is accepted.
pub(crate) struct FrameTask {
    pub project: Project,
    pub project_path: Option<PathBuf>,
    pub time: Time,
    pub size: [u32; 2],
    pub path: PathBuf,
}

/// Share the ordinary frame renderer and staging/publication contract with the
/// explicitly granted automation job, without taking the UI dialog's ownership.
pub(crate) fn write_frame_png(
    project: Project,
    project_path: Option<PathBuf>,
    time: Time,
    path: PathBuf,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let size = project.settings.canvas;
    FrameTask {
        project,
        project_path,
        time,
        size,
        path,
    }
    .write(cancel)
}

pub(crate) fn start_frame(ctx: &Context, app: &mut EditorApp, path: PathBuf) -> bool {
    // The frame is rendered with the finished masks, read by decoders of its own.
    let masks = app.mask_analysis.masks().bindings();
    start_frame_with(ctx, app, path, move |task, cancel| {
        let masks = ct_engine::background_masks::BackgroundMasks::new(masks).unwrap_or_default();
        task.write_with_masks(&cancel, &masks)
    })
}

pub(crate) fn start_frame_with(
    ctx: &Context,
    app: &mut EditorApp,
    path: PathBuf,
    work: impl FnOnce(FrameTask, Arc<AtomicBool>) -> Result<(), String> + Send + 'static,
) -> bool {
    if app.state.export_run.is_some() {
        return false;
    }
    let task = FrameTask {
        project: app.root_project().clone(),
        project_path: app.doc.path.clone(),
        time: crate::ui::groups::root_time(app, app.state.playhead),
        size: app.root_project().settings.canvas,
        path: path.clone(),
    };
    if let Err(error) = validate_destination(&task.project, task.project_path.as_deref(), &path) {
        app.notify(error.localized(), true);
        return false;
    }
    match ExportRun::launch(ctx, path, move |cancel, _progress| {
        catch_unwind(AssertUnwindSafe(|| work(task, cancel)))
            .unwrap_or_else(|_| Err(tr("export-worker-failed")))
    }) {
        Ok(run) => app.state.export_run = Some(run),
        Err(error) => {
            app.notify(
                ct_i18n::tr!("export-failed-detail", error = error.to_string()),
                true,
            );
            return false;
        }
    }
    ctx.request_repaint();
    true
}

#[cfg(test)]
mod tests;
