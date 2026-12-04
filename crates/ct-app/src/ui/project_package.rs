//! Portable project archives run on a cancellable worker, outside the UI thread.

use crate::ui::direction::ShowMirrored as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use crossbeam_channel::{Receiver, bounded};
use ct_i18n::tr;
use egui::Context;

use crate::app::{EditorApp, Pending};
use crate::project_package::{self, PackageError, Progress};

struct Job {
    cancel: Arc<AtomicBool>,
    progress: Receiver<Progress>,
    result: Receiver<Result<Option<PathBuf>, PackageError>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[derive(Default)]
pub struct State {
    job: Option<Job>,
    completed: u64,
    total: u64,
    unpacking: bool,
}

impl State {
    pub fn is_busy(&self) -> bool {
        self.job.is_some()
    }

    pub fn cancel(&self) {
        if let Some(job) = &self.job {
            job.cancel.store(true, Ordering::Release);
        }
    }
}

pub fn pack_dialog(ctx: &Context, app: &mut EditorApp) {
    if app.state.project_package.is_busy() {
        return;
    }
    if let Some(path) = rfd::FileDialog::new()
        .set_title(tr("package-pack"))
        .set_file_name(format!("{}.{}", app.doc.name(), ct_brand::PACKAGE_EXT))
        .add_filter(tr("package-filter"), &[ct_brand::PACKAGE_EXT])
        .save_file()
    {
        begin_pack(ctx, app, path);
    }
}

pub fn unpack_dialog(ctx: &Context, app: &mut EditorApp) {
    if app.state.project_package.is_busy() {
        return;
    }
    let Some(source) = rfd::FileDialog::new()
        .set_title(tr("package-unpack"))
        .add_filter(tr("package-filter"), &[ct_brand::PACKAGE_EXT])
        .pick_file()
    else {
        return;
    };
    let Some(parent) = rfd::FileDialog::new()
        .set_title(tr("package-destination"))
        .pick_folder()
    else {
        return;
    };
    // Generated folder names also work when archives come from another platform.
    let destination = (1..)
        .map(|index| parent.join(format!("project-{index}")))
        .find(|path| !path.exists())
        .expect("unbounded folder sequence");
    begin_unpack(ctx, app, source, destination);
}

pub fn begin_pack(ctx: &Context, app: &mut EditorApp, destination: PathBuf) {
    app.finish_live_edit();
    let project = app.root_project().clone();
    start(ctx, app, false, move |cancel, progress| {
        project_package::pack(&project, &destination, cancel, progress).map(|()| None)
    });
}

pub fn begin_unpack(ctx: &Context, app: &mut EditorApp, source: PathBuf, destination: PathBuf) {
    start(ctx, app, true, move |cancel, progress| {
        project_package::unpack(&source, &destination, cancel, progress).map(Some)
    });
}

fn start(
    ctx: &Context,
    app: &mut EditorApp,
    unpacking: bool,
    task: impl FnOnce(&AtomicBool, &mut dyn FnMut(Progress)) -> Result<Option<PathBuf>, PackageError>
    + Send
    + 'static,
) {
    if app.state.project_package.is_busy() {
        return;
    }
    let cancel = Arc::new(AtomicBool::new(false));
    let task_cancel = cancel.clone();
    let (progress_tx, progress) = bounded(1);
    let (result_tx, result) = bounded(1);
    let ctx = ctx.clone();
    let thread = std::thread::Builder::new()
        .name("project-package".into())
        .spawn(move || {
            let result = task(&task_cancel, &mut |progress| {
                let _ = progress_tx.try_send(progress);
                ctx.request_repaint();
            });
            let _ = result_tx.send(result);
            ctx.request_repaint();
        });
    match thread {
        Ok(thread) => {
            app.state.project_package = State {
                job: Some(Job {
                    cancel,
                    progress,
                    result,
                    thread: Some(thread),
                }),
                unpacking,
                completed: 0,
                total: 0,
            };
        }
        Err(error) => {
            log::warn!("cannot start package worker: {error}");
            app.notify(tr("package-error"), true);
        }
    }
}

pub fn update(app: &mut EditorApp) {
    let state = &mut app.state.project_package;
    let Some(job) = &state.job else { return };
    for progress in job.progress.try_iter() {
        state.completed = progress.completed_bytes;
        state.total = progress.total_bytes;
    }
    let result = match job.result.try_recv() {
        Ok(result) => result,
        Err(crossbeam_channel::TryRecvError::Empty) => return,
        Err(crossbeam_channel::TryRecvError::Disconnected) => {
            state.job = None;
            app.notify(tr("package-error"), true);
            return;
        }
    };
    state.job = None;
    match result {
        Ok(Some(path)) => app.request(Pending::Open(Some(path))),
        Ok(None) => app.notify(tr("package-saved"), false),
        Err(PackageError::Cancelled) => app.notify(tr("package-cancelled"), false),
        Err(error) => {
            log::warn!("project package failed: {error}");
            let message = match &error {
                PackageError::MissingFile(path) => {
                    ct_i18n::tr!("package-missing", path = path.display().to_string())
                }
                PackageError::DestinationExists(path) => {
                    ct_i18n::tr!("package-exists", path = path.display().to_string())
                }
                _ => tr("package-error"),
            };
            app.notify(message, true);
        }
    }
}

pub fn show(ctx: &Context, app: &mut EditorApp) {
    let state = &app.state.project_package;
    if !state.is_busy() {
        return;
    }
    let modal = egui::Modal::new(egui::Id::new("project-package")).show_mirrored(ctx, |ui| {
        ui.set_width(380.0);
        ui.heading(tr(if state.unpacking {
            "package-unpacking"
        } else {
            "package-packing"
        }));
        let fraction = if state.total == 0 {
            0.0
        } else {
            state.completed as f32 / state.total as f32
        };
        ui.add(egui::ProgressBar::new(fraction).show_percentage());
        ui.label(tr("package-progress-hint"));
        if ui.button(tr("dialog-cancel")).clicked() {
            state.cancel();
        }
    });
    if modal.should_close() {
        state.cancel();
    }
}
