//! Paused root frame admission; rendering/publication stays in the shared writer.
use super::{Code, EditorApp, Failure};
use crate::{
    automation::{protocol::TimelineEndInfo, session::timeline_end},
    export_delivery::Progress,
    ui::export_dialog::{ExportRun, write_frame_png},
};
use ct_model::{Project, Time};
use egui::Context;
use std::{path::PathBuf, time::Instant};

pub(super) fn admit(app: &EditorApp) -> Result<Time, Failure> {
    if !app.doc.editor.path().is_empty() {
        return Err(Failure::new(
            Code::InvalidEdit,
            "frame export requires root focus",
        ));
    }
    let canvas = &app.state.canvas;
    if !app.automation_range_ready()
        || canvas.motion_edit.is_some()
        || canvas.cursor_edit.is_some()
        || canvas.region_edit.is_some()
        || canvas.drag.is_some()
        || canvas.pan_drag.is_some()
        || canvas.crop_drag.is_some()
    {
        return Err(Failure::new(
            Code::Busy,
            "pause playback and finish the active preview or view operation first",
        ));
    }
    let end = match timeline_end::inspect(&app.root_project().timeline) {
        TimelineEndInfo::Known { time } => time.0,
        TimelineEndInfo::Invalid {} => {
            return Err(Failure::new(
                Code::InvalidEdit,
                "the root timeline end is unrepresentable",
            ));
        }
    };
    let time = app.state.playhead;
    if time.ticks() < 0 || time.ticks() > end {
        return Err(Failure::new(
            Code::InvalidEdit,
            "frame export requires the current nonnegative tick within the root timeline end",
        ));
    }
    Ok(time)
}

pub(super) fn launch(
    ctx: &Context,
    path: PathBuf,
    project: Project,
    project_path: Option<PathBuf>,
    time: Time,
) -> std::io::Result<ExportRun> {
    let ctx_t = ctx.clone();
    ExportRun::launch(ctx, path.clone(), move |cancel, progress| {
        let started = Instant::now();
        let report = |done| {
            if let Ok(mut slot) = progress.lock() {
                *slot = Some(Progress::Rendering(ct_engine::export::Progress {
                    done,
                    total: 1,
                    elapsed: started.elapsed(),
                }));
            }
            ctx_t.request_repaint();
        };
        report(0);
        write_frame_png(project, project_path, time, path, &cancel)?;
        report(1);
        Ok(())
    })
}

#[cfg(test)]
#[path = "frame_png/tests.rs"]
mod tests;
