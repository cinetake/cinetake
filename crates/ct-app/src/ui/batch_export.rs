//! Editable export queue with one cancellable background worker.

use crate::ui::direction::ShowMirrored as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use crate::export_delivery::Progress;
use ct_i18n::tr;
use egui::{Context, Grid, Id, Modal, RichText};

use crate::app::EditorApp;
use crate::batch_export::{self, Event, Failure, Item, Outcome};
use crate::export_presets::{ExportOptions, Format};

mod rows;

#[derive(Clone)]
pub struct Row {
    pub item: Item,
    pub running: bool,
    pub progress: Option<Progress>,
    pub outcome: Option<Outcome>,
    pub caption_animation_omitted: bool,
    pub marking: Option<crate::export_marking::Outlook>,
}

struct Job {
    cancel: Arc<AtomicBool>,
    rows: Arc<Mutex<Vec<Row>>>,
    done: crossbeam_channel::Receiver<()>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub struct State {
    pub rows: Vec<Row>,
    pub selected: Option<usize>,
    pub output_directory: PathBuf,
    job: Option<Job>,
    error: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            selected: None,
            job: None,
            error: None,
            output_directory: directories::UserDirs::new()
                .and_then(|dirs| dirs.video_dir().map(|path| path.to_owned()))
                .unwrap_or_else(std::env::temp_dir),
        }
    }
}

impl State {
    pub fn is_running(&self) -> bool {
        self.job.is_some()
    }
    pub fn cancel(&self) {
        if let Some(job) = &self.job {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }
    /// Cancels a running queue (the window is closing) without blocking on its
    /// worker. Whether the worker still runs; its staging file is removed by then.
    pub(crate) fn stop(&mut self) -> bool {
        self.cancel();
        self.poll();
        self.is_running()
    }
    fn finished(&self) -> bool {
        !self.is_running() && self.rows.iter().any(|row| row.outcome.is_some())
    }

    pub fn add_projects(&mut self, paths: Vec<PathBuf>) {
        if self.is_running() {
            return;
        }
        for project in paths {
            let stem = project.file_stem().unwrap_or_default().to_string_lossy();
            let options = ExportOptions::default();
            let mut output = self
                .output_directory
                .join(format!("{stem}.{}", options.extension()));
            let mut suffix = 2;
            while self.rows.iter().any(|row| {
                row.item
                    .output
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&output.to_string_lossy())
            }) {
                output = self
                    .output_directory
                    .join(format!("{stem}-{suffix}.{}", options.extension()));
                suffix += 1;
            }
            self.rows.push(Row {
                item: Item {
                    delivery: crate::export_delivery::Delivery::File,
                    project,
                    output,
                    options,
                },
                running: false,
                progress: None,
                outcome: None,
                caption_animation_omitted: false,
                marking: None,
            });
        }
        if self.selected.is_none() && !self.rows.is_empty() {
            self.selected = Some(0);
        }
    }

    pub fn start(&mut self, ctx: &Context) {
        if self.is_running() || self.rows.is_empty() {
            return;
        }
        for row in &mut self.rows {
            row.outcome = None;
            row.caption_animation_omitted = false;
            row.marking = None;
            row.progress = None;
            row.running = false;
        }
        self.error = None;
        let items: Vec<_> = self.rows.iter().map(|row| row.item.clone()).collect();
        let rows = Arc::new(Mutex::new(self.rows.clone()));
        let worker_rows = rows.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let (done_tx, done) = crossbeam_channel::bounded(1);
        let ctx = ctx.clone();
        let language = ct_i18n::language();
        let thread = std::thread::Builder::new()
            .name("batch-export".into())
            .spawn(move || {
                batch_export::run_in_language(&items, language, &worker_cancel, |event| {
                    if let Ok(mut rows) = worker_rows.lock() {
                        match event {
                            Event::Started { index } => rows[index].running = true,
                            Event::Marking { index, outlook } => {
                                rows[index].marking = Some(outlook)
                            }
                            Event::CaptionAnimationOmitted { index } => {
                                rows[index].caption_animation_omitted = true
                            }
                            Event::Progress { index, progress } => {
                                rows[index].progress = Some(progress)
                            }
                            Event::Finished { index, outcome } => {
                                rows[index].running = false;
                                rows[index].outcome = Some(outcome);
                            }
                        }
                    }
                    ctx.request_repaint();
                });
                let _ = done_tx.send(());
                ctx.request_repaint();
            });
        match thread {
            Ok(thread) => {
                self.job = Some(Job {
                    cancel,
                    rows,
                    done,
                    thread: Some(thread),
                })
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn poll(&mut self) {
        let Some(job) = &self.job else {
            return;
        };
        let result = job.done.try_recv();
        if let Ok(rows) = job.rows.lock() {
            self.rows.clone_from(&rows);
        }
        match result {
            Ok(()) => self.job = None,
            Err(crossbeam_channel::TryRecvError::Disconnected) => {
                self.job = None;
                self.error = Some(tr("batch-worker-ended"));
                for row in &mut self.rows {
                    row.running = false;
                }
            }
            Err(crossbeam_channel::TryRecvError::Empty) => {}
        }
    }
}

pub fn open(app: &mut EditorApp) {
    if app.state.batch_export.is_none() {
        app.state.batch_export = Some(State::default());
    }
}

pub fn show(ctx: &Context, app: &mut EditorApp) {
    let Some(mut state) = app.state.batch_export.take() else {
        return;
    };
    state.poll();
    let mut close = false;
    let running = state.is_running();
    if running {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
    let finished = state.finished();
    let modal = Modal::new(Id::new("batch-export")).show_mirrored(ctx, |ui| {
        ui.set_width(670.0);
        ui.heading(tr("batch-title"));
        ui.label(tr("batch-hint"));
        ui.add_enabled_ui(!running && !finished, |ui| {
            ui.horizontal(|ui| {
                if ui.button(tr("batch-add")).clicked()
                    && let Some(paths) = rfd::FileDialog::new()
                        .add_filter(tr("batch-project-filter"), &[ct_brand::PROJECT_EXT])
                        .pick_files()
                {
                    state.add_projects(paths);
                }
                if ui.button(tr("batch-folder")).clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .set_directory(&state.output_directory)
                        .pick_folder()
                {
                    for row in &mut state.rows {
                        if let Some(name) = row.item.output.file_name() {
                            row.item.output = path.join(name);
                        }
                    }
                    state.output_directory = path;
                }
            });
            ui.label(RichText::new(state.output_directory.display().to_string()).small());
        });
        rows::show(ui, &mut state, !running && !finished);
        if let Some(index) = state.selected.filter(|&index| index < state.rows.len()) {
            ui.separator();
            ui.add_enabled_ui(!running && !finished, |ui| {
                rows::settings(ui, &mut state.rows[index].item);
            });
        }
        if let Some(error) = &state.error {
            ui.colored_label(
                crate::theme::brand::RECORD,
                ct_i18n::tr!("batch-error-detail", error = error.clone()),
            );
        }
        ui.separator();
        ui.horizontal(|ui| {
            if running {
                let done = state
                    .rows
                    .iter()
                    .filter(|row| row.outcome.is_some())
                    .count();
                ui.label(ct_i18n::tr!(
                    "batch-count",
                    done = done as i64,
                    total = state.rows.len() as i64
                ));
                if ui.button(tr("batch-cancel")).clicked() {
                    state.cancel();
                }
            } else if finished {
                let succeeded = state
                    .rows
                    .iter()
                    .filter(|row| row.outcome == Some(Outcome::Completed))
                    .count();
                ui.label(ct_i18n::tr!(
                    "batch-summary",
                    done = succeeded as i64,
                    total = state.rows.len() as i64
                ));
                if ui.button(tr("batch-edit")).clicked() {
                    for row in &mut state.rows {
                        row.outcome = None;
                        row.caption_animation_omitted = false;
                        row.marking = None;
                        row.progress = None;
                    }
                }
                if ui.button(tr("batch-close")).clicked() {
                    close = true;
                }
            } else {
                if ui
                    .add_enabled(!state.rows.is_empty(), egui::Button::new(tr("batch-start")))
                    .clicked()
                {
                    state.start(ctx);
                }
                if ui.button(tr("batch-close")).clicked() {
                    close = true;
                }
            }
        });
    });
    if modal.should_close() {
        if state.is_running() {
            state.cancel();
        } else {
            close = true;
        }
    }
    if !close {
        app.state.batch_export = Some(state);
    }
}

fn error_text(error: &Failure) -> String {
    match error {
        Failure::MissingFile(path) => {
            ct_i18n::tr!("batch-missing-file", path = path.display().to_string())
        }
        Failure::OutputExists(path) => {
            ct_i18n::tr!("batch-output-exists", path = path.display().to_string())
        }
        Failure::DuplicateOutput(path) => {
            ct_i18n::tr!("batch-output-duplicate", path = path.display().to_string())
        }
        Failure::InvalidOutput(path) => {
            ct_i18n::tr!("batch-output-invalid", path = path.display().to_string())
        }
        Failure::Project(error) => ct_i18n::tr!("batch-project-error", error = error.clone()),
        Failure::Io(error) | Failure::Export(error) => {
            ct_i18n::tr!("batch-error-detail", error = error.clone())
        }
    }
}
