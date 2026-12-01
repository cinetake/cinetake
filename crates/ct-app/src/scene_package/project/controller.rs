//! The import of a project package as a new project, as a window of the editor.
//!
//! Two pieces of background work with the person's decision between them: the
//! package is admitted, its report is shown and a destination is chosen, and only
//! then are the media read and the project built ([`job::run`]). The open document
//! is not touched until the new project folder exists; then it is opened through
//! the editor's ordinary request, which asks about unsaved changes first.
//!
//! Media decoding runs in the Windows AppContainer helper.

use super::{
    Admitted, Issue, Progress as Reading, Report, adapter,
    confined::{Limits, Runtime},
    import::{self, Line},
    job, read,
};
use crate::{EditorApp, app::Pending, scene_package::reader::archive as shared};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};

#[cfg(all(test, windows))]
mod tests;

/// The imported media must pass through the platform's confined decoder.
pub const fn enabled() -> bool {
    cfg!(windows)
}

/// What the background work is at, for the window.
#[derive(Clone, Copy, Debug)]
pub(super) enum Shown {
    Reading(Reading),
    Importing(job::Progress),
}

/// What the window shows of a finished import.
pub(super) struct Finished {
    pub folder: PathBuf,
    /// The project file in it.
    pub project: PathBuf,
    pub lines: Vec<Line>,
    pub notes: Vec<adapter::Note>,
    /// Warnings and notes of the media check.
    pub media: Report,
    pub left_behind: Vec<PathBuf>,
}

pub(super) enum State {
    Idle,
    Reading,
    /// Not admitted: invalid, or refused by the profile.
    Refused(Report),
    /// Admitted and held: the report is shown, the destination is asked for.
    Ready {
        admitted: Box<Admitted>,
        lines: Vec<Line>,
    },
    Importing,
    /// The import ended without a project; nothing of it is left but what
    /// `left_behind` names.
    Failed {
        report: Report,
        left_behind: Vec<PathBuf>,
    },
    Done(Box<Finished>),
}

enum Outcome {
    /// An admitted package the editor can hold, with the lines of its import
    /// report.
    Read(Result<(Box<Admitted>, Vec<Line>), Report>),
    Imported(Vec<Line>, Result<job::Done, job::Failed>),
}

struct Worker {
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<Outcome>>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        // A run that is given up removes what it created before it ends. Waiting
        // for that here is for the end of the editor only: a window that is closed
        // hands its run to `Review::ending` instead.
        self.cancel.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub struct Review {
    pub(super) open: bool,
    pub(super) path: Option<PathBuf>,
    /// The folder that receives the project folder, and the folder's name.
    pub(super) parent: Option<PathBuf>,
    pub(super) name: String,
    /// Why the chosen destination cannot be used, if it cannot.
    pub(super) problem: Option<Report>,
    pub(super) state: State,
    worker: Option<Worker>,
    /// When the import that is running was started.
    started: Option<std::time::Instant>,
    /// Runs whose window was closed: cancelled, and cleaning up in the background.
    /// `update` takes what they report when they end.
    ending: Vec<Worker>,
    pub(super) progress: Arc<Mutex<Option<Shown>>>,
    /// The confined runtime of a test, in place of the installed one.
    #[cfg(test)]
    pub(super) runtime: Option<Runtime>,
}

impl Default for Review {
    fn default() -> Self {
        Self {
            open: false,
            path: None,
            parent: None,
            name: String::new(),
            problem: None,
            state: State::Idle,
            worker: None,
            started: None,
            ending: Vec::new(),
            progress: Arc::default(),
            #[cfg(test)]
            runtime: None,
        }
    }
}

impl Review {
    pub fn is_busy(&self) -> bool {
        self.worker.is_some()
    }
    /// The package the open window reads, if the window is open.
    pub fn open_package(&self) -> Option<&Path> {
        self.open.then_some(self.path.as_deref()).flatten()
    }
    /// How long the import that is running has run.
    pub(super) fn importing_for(&self) -> Option<std::time::Duration> {
        self.started.map(|started| started.elapsed())
    }
    /// The folder an import would create, once a parent is chosen.
    pub(super) fn destination(&self) -> Option<PathBuf> {
        self.parent.as_ref().map(|parent| parent.join(&self.name))
    }
    fn runtime(&self) -> Result<Runtime, Report> {
        // A test names its runtime. The installed one is never looked for from a
        // test, also not by one that forgot to name its own.
        #[cfg(test)]
        return self
            .runtime
            .clone()
            .ok_or_else(|| failure("SBX-001", "The test named no confined runtime."));
        #[cfg(not(test))]
        super::confined::installed()
    }
}

pub fn can_open(app: &EditorApp) -> bool {
    enabled()
        && (app.project_import.open || crate::automation::session::mutation_ready(app).is_ok())
}

pub fn open(app: &mut EditorApp) {
    if can_open(app) {
        app.project_import.open = true;
    }
}

/// Closes the window at once. A running import is cancelled and removes what it
/// created in the background; `update` says afterwards what it could not remove.
pub fn close(app: &mut EditorApp) {
    let closed = std::mem::take(&mut app.project_import);
    let Review {
        worker, mut ending, ..
    } = closed;
    if let Some(worker) = worker {
        worker.cancel.store(true, Ordering::Release);
        ending.push(worker);
    }
    app.project_import.ending = ending;
}

/// The project of a finished import, while it is not the open document: the
/// person kept the document that was open when the editor asked about its unsaved
/// changes, and the window offers the new project again.
pub(super) fn unopened(app: &EditorApp) -> Option<&Path> {
    let State::Done(done) = &app.project_import.state else {
        return None;
    };
    (app.doc.path.as_deref() != Some(done.project.as_path())).then_some(done.project.as_path())
}

/// Opens the project of a finished import the editor's ordinary way, which asks
/// about unsaved changes first.
pub(super) fn open_project(app: &mut EditorApp) {
    if let Some(project) = unopened(app).map(Path::to_owned) {
        app.request(Pending::Open(Some(project)));
    }
}

pub(super) fn cancel(app: &mut EditorApp) {
    if let Some(worker) = &app.project_import.worker {
        worker.cancel.store(true, Ordering::Release);
    }
}

/// Takes a package and starts its admission.
pub fn open_path(app: &mut EditorApp, ctx: &egui::Context, path: PathBuf) {
    open(app);
    if app.project_import.open && !app.project_import.is_busy() {
        select_path(app, ctx, path);
    }
}

pub(super) fn select_path(app: &mut EditorApp, ctx: &egui::Context, path: PathBuf) {
    let review = &mut app.project_import;
    if review.is_busy() {
        return;
    }
    // The folder is named after the package until the person names it otherwise.
    review.name = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().trim().to_owned())
        .filter(|stem| !stem.is_empty())
        .unwrap_or_else(|| "Project".into());
    review.path = Some(path.clone());
    review.problem = None;
    review.state = State::Reading;
    *review.progress.lock().unwrap() = None;
    let cancel = Arc::new(AtomicBool::new(false));
    let (flag, progress, repaint) = (cancel.clone(), review.progress.clone(), ctx.clone());
    let thread = std::thread::Builder::new()
        .name("project-import-admission".into())
        .spawn(move || {
            let read = read(&path, &flag, |bytes| {
                *progress.lock().unwrap() = Some(Shown::Reading(bytes));
                repaint.request_repaint();
            });
            // What the editor cannot hold is said now, before a destination is
            // asked for and minutes of decoding begin. The check asks the text
            // layout where captions stand, which may read the system's fonts
            // first: here, not on the thread that draws.
            let read = read.and_then(|admitted| {
                let plan = import::plan(&admitted.manifest);
                adapter::check(&plan).map(|()| (Box::new(admitted), plan.report))
            });
            repaint.request_repaint();
            Outcome::Read(read)
        });
    review.worker = thread.ok().map(|thread| Worker {
        cancel,
        thread: Some(thread),
    });
    if review.worker.is_none() {
        review.state = State::Refused(failure("IO-001", "Cannot start the admission."));
    }
}

fn failure(code: &str, message: &str) -> Report {
    Report::blocked(Issue::error(code, "", message))
}

/// Chooses the folder that receives the project folder.
pub(super) fn choose_destination(app: &mut EditorApp, parent: PathBuf) {
    app.project_import.parent = Some(parent);
    app.project_import.problem = None;
}

/// Starts the import of the admitted package into the chosen destination.
pub(super) fn start(app: &mut EditorApp, ctx: &egui::Context) {
    let review = &mut app.project_import;
    if review.is_busy() || !matches!(review.state, State::Ready { .. }) {
        return;
    }
    let Some(parent) = review.parent.clone() else {
        return;
    };
    let folder = match job::destination(&parent, &review.name) {
        Ok(folder) => folder,
        Err(report) => {
            // The package stays admitted: another name or folder can be chosen.
            review.problem = Some(report);
            return;
        }
    };
    review.problem = None;
    let runtime = match review.runtime() {
        Ok(runtime) => runtime,
        Err(report) => {
            review.state = State::Failed {
                report,
                left_behind: Vec::new(),
            };
            return;
        }
    };
    let State::Ready { admitted, lines } = std::mem::replace(&mut review.state, State::Importing)
    else {
        unreachable!("checked above");
    };
    *review.progress.lock().unwrap() = None;
    review.started = Some(std::time::Instant::now());
    let cancel = Arc::new(AtomicBool::new(false));
    let (flag, progress, repaint) = (cancel.clone(), review.progress.clone(), ctx.clone());
    let thread = std::thread::Builder::new()
        .name("project-import".into())
        .spawn(move || {
            let limits = Limits::of(&admitted.manifest);
            let done = job::run(&admitted, &folder, &runtime, limits, &flag, &|stage| {
                *progress.lock().unwrap() = Some(Shown::Importing(stage));
                repaint.request_repaint();
            });
            repaint.request_repaint();
            Outcome::Imported(lines, done)
        });
    review.worker = thread.ok().map(|thread| Worker {
        cancel,
        thread: Some(thread),
    });
    if review.worker.is_none() {
        review.state = State::Failed {
            report: failure("IO-001", "Cannot start the import."),
            left_behind: Vec::new(),
        };
    }
}

/// Takes what the runs of closed windows report when they end: what could not be
/// removed is said in the editor's notice, and so is a project folder that was
/// already published when the window closed.
fn settle(app: &mut EditorApp, ctx: &egui::Context) {
    let review = &mut app.project_import;
    if review.ending.is_empty() {
        return;
    }
    let (mut left, mut published) = (Vec::new(), Vec::new());
    for mut worker in std::mem::take(&mut review.ending) {
        if !worker.thread.as_ref().is_some_and(JoinHandle::is_finished) {
            review.ending.push(worker);
            continue;
        }
        match worker.thread.take().and_then(|thread| thread.join().ok()) {
            Some(Outcome::Imported(_, Err(failed))) => left.extend(failed.left_behind),
            Some(Outcome::Imported(_, Ok(done))) => {
                left.extend(done.left_behind);
                published.push(done.folder);
            }
            Some(Outcome::Read(_)) | None => {}
        }
    }
    if !review.ending.is_empty() {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
    let named = |paths: &[PathBuf]| {
        let names: Vec<_> = paths
            .iter()
            .map(|path| path.display().to_string())
            .collect();
        crate::scene_package::shotlist::display_text(&names.join(", "), false)
    };
    if !left.is_empty() {
        let text = ct_i18n::tr!("project-import-left-behind", path = named(&left));
        app.notify(text, true);
    } else if !published.is_empty() {
        let text = ct_i18n::tr!("project-import-done", folder = named(&published));
        app.notify(text, false);
    }
}

/// Takes the result of finished background work. Called every frame.
pub fn update(app: &mut EditorApp, ctx: &egui::Context) {
    settle(app, ctx);
    let review = &mut app.project_import;
    let Some(worker) = &mut review.worker else {
        return;
    };
    if !worker.thread.as_ref().is_some_and(JoinHandle::is_finished) {
        // The stages of an import have no events of their own to repaint on.
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        return;
    }
    let outcome = worker.thread.take().and_then(|thread| thread.join().ok());
    review.worker = None;
    review.started = None;
    *review.progress.lock().unwrap() = None;
    // The window says an issue in the person's language and by its code. What the
    // reader itself says about it, in English and in more detail, is in the log.
    let said = match &outcome {
        Some(Outcome::Read(Ok((admitted, _)))) => Some(&admitted.manifest.report),
        Some(Outcome::Read(Err(report))) => Some(report),
        Some(Outcome::Imported(_, Ok(done))) => Some(&done.media),
        Some(Outcome::Imported(_, Err(failed))) => Some(&failed.report),
        None => None,
    };
    for issue in said.into_iter().flat_map(|report| &report.issues) {
        log::info!(
            "project import: {} {}: {}",
            issue.code,
            issue.pointer,
            issue.message
        );
    }
    match outcome {
        Some(Outcome::Read(Ok((admitted, lines)))) => {
            review.state = State::Ready { admitted, lines };
        }
        Some(Outcome::Read(Err(report))) => review.state = State::Refused(report),
        Some(Outcome::Imported(lines, Ok(done))) => {
            let project = done.project.clone();
            review.state = State::Done(Box::new(Finished {
                folder: done.folder,
                project: done.project,
                lines,
                notes: done.notes,
                media: done.media,
                left_behind: done.left_behind,
            }));
            // The editor's own way of opening a project: an unsaved document is
            // asked about first, and this window keeps its report meanwhile.
            app.request(Pending::Open(Some(project)));
        }
        Some(Outcome::Imported(_, Err(failed))) => {
            review.state = State::Failed {
                report: failed.report,
                left_behind: failed.left_behind,
            };
        }
        None => {
            review.state = State::Failed {
                report: failure("IO-001", "The background work ended unexpectedly."),
                left_behind: Vec::new(),
            };
        }
    }
}

/// A `.scenepkg` that was dropped on the window is taken by its kind: a shot list
/// by the guide, a project (and whatever cannot be read as a package at all, so
/// that its report is shown) by this window. Takes and recordings are left to what
/// the editor did with them before; `false` says so.
fn dropped(app: &mut EditorApp, ctx: &egui::Context, path: &Path) -> bool {
    if !enabled() {
        return false;
    }
    match kind(path).as_deref() {
        Some("shotlist") => {
            crate::scene_package::shotlist::open_path(app, path.to_owned());
            true
        }
        Some("takes" | "recording") => false,
        _ => {
            open_path(app, ctx, path.to_owned());
            true
        }
    }
}

/// Takes the Scene Packages among dropped files that this window or the shot list
/// guide reads, the first of them, and returns the files that are left for what
/// the editor does with dropped files otherwise. Without the development switch
/// every file is left.
pub fn take_dropped(app: &mut EditorApp, ctx: &egui::Context, files: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut left = Vec::new();
    let mut taken = false;
    for file in files {
        if !is_package(&file) || !enabled() {
            left.push(file);
        } else if taken {
            // One package at a time; a second one is not taken for media either.
        } else if dropped(app, ctx, &file) {
            taken = true;
        } else {
            left.push(file);
        }
    }
    left
}

/// Whether a dropped file is a Scene Package by its name.
fn is_package(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("scenepkg"))
}

/// The kind a package names, to decide which reader takes it. The package is read
/// as admission reads it and no laxer: the pinned file, its directory and local
/// headers, the manifest with its size and CRC-32, and strict JSON. `None` for a
/// file that fails any of that, and for a manifest that is no Scene Package or
/// names no kind: this window takes it, and its admission reports why.
fn kind(path: &Path) -> Option<String> {
    let quiet = AtomicBool::new(false);
    let manifest = shared::manifest(path, &quiet).ok()?;
    let root = manifest.value.as_object()?;
    if root.get("format")?.as_str()? != "scene-package" {
        return None;
    }
    root.get("kind")?.as_str().map(str::to_owned)
}
