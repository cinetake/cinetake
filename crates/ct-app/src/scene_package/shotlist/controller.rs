use super::{
    archive,
    guide::{Guide, UpdateDecision},
    report::{Issue, Report},
};
use crate::{EditorApp, scoped_editor::EditorOwner};
use ct_model::{ClipId, Time};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};

const MAX_GUIDES: usize = 8;

pub struct Review {
    pub(super) open: bool,
    pub(super) path: Option<PathBuf>,
    pub(super) guides: Vec<Active>,
    pub(super) selected: Option<usize>,
    pub(super) candidate: Option<Candidate>,
    pub(super) report: Option<Report>,
    pub(super) status: &'static str,
    pub(super) progress: Arc<Mutex<Option<archive::Progress>>>,
    association: Option<(EditorOwner, u64)>,
    stamp: Option<Stamp>,
    transition: Arc<()>,
    worker: Option<Worker>,
}
impl Default for Review {
    fn default() -> Self {
        Self {
            open: false,
            path: None,
            guides: Vec::new(),
            selected: None,
            candidate: None,
            report: None,
            status: "shotlist-idle",
            progress: Default::default(),
            association: None,
            stamp: None,
            transition: Arc::new(()),
            worker: None,
        }
    }
}
impl Review {
    /// The package the open guide was given, for the test of the reader that
    /// hands one over.
    #[cfg(test)]
    pub(in crate::scene_package) fn chosen(&self) -> Option<&std::path::Path> {
        self.path.as_deref().filter(|_| self.open)
    }
    pub fn is_busy(&self) -> bool {
        self.worker.is_some()
    }
    /// A passive accepted guide does not block ordinary editing or recording.
    pub fn is_reviewing(&self) -> bool {
        self.is_busy() || self.candidate.is_some()
    }
    pub(super) fn active(&self) -> Option<&Active> {
        self.selected.and_then(|i| self.guides.get(i))
    }
    fn cancel(&mut self) {
        if let Some(worker) = &self.worker {
            worker.cancel.store(true, Ordering::Release);
        }
        self.candidate = None;
        self.stamp = None;
        self.status = "shotlist-cancelled";
    }
}
impl Drop for Review {
    fn drop(&mut self) {
        // App shutdown owns retirement. Window Close never waits on native/FS I/O.
        self.cancel();
        if let Some(mut worker) = self.worker.take()
            && let Some(thread) = worker.thread.take()
        {
            let _ = thread.join();
        }
    }
}

pub(super) struct Active {
    pub guide: Guide,
    _custody: archive::Admitted,
}
pub(super) struct Candidate {
    pub admitted: archive::Admitted,
    pub preview: Guide,
}
struct Worker {
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<Outcome>>,
}
enum Outcome {
    Read(Result<Box<archive::Admitted>, Report>),
    Verified(Box<Candidate>, Result<(), Report>),
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

struct Stamp {
    owner: EditorOwner,
    document: u64,
    epoch: u64,
    revision: u64,
    path: Option<PathBuf>,
    focus: Vec<ClipId>,
    selection: Vec<ClipId>,
    range: Option<(Time, Time)>,
    transition: Arc<()>,
}
impl Stamp {
    fn capture(app: &EditorApp) -> Self {
        Self {
            owner: app.doc.editor.owner(),
            document: app.doc.instance_id(),
            epoch: app.doc.editor.identity_epoch(),
            revision: app.doc.editor.revision(),
            path: app.doc.path.clone(),
            focus: app.doc.editor.path().to_vec(),
            selection: app.state.selection.clone(),
            range: app.state.timeline.range,
            transition: app.shotlist.transition.clone(),
        }
    }
    fn current(&self, app: &EditorApp) -> bool {
        self.owner == app.doc.editor.owner()
            && self.document == app.doc.instance_id()
            && self.epoch == app.doc.editor.identity_epoch()
            && self.revision == app.doc.editor.revision()
            && self.path == app.doc.path
            && self.focus == app.doc.editor.path()
            && self.selection == app.state.selection
            && self.range == app.state.timeline.range
            && Arc::ptr_eq(&self.transition, &app.shotlist.transition)
            && !app.has_open_live_edit()
            && !app.is_dragging_edit()
            && !app.is_recorder_open()
            && !app.is_placing_recording()
            && !app.is_placing_narration()
    }
}

fn idle(app: &EditorApp) -> bool {
    cfg!(windows)
        && !app.takes.is_reviewing()
        && !app.has_open_live_edit()
        && !app.is_dragging_edit()
        && !app.is_recorder_open()
        && !app.is_placing_recording()
        && !app.is_placing_narration()
        && app.state.pending.is_none()
        && app.state.export_dialog.is_none()
        && app.state.export_run.is_none()
        && app.state.batch_export.is_none()
        && !app.state.project_package.is_busy()
        && !app.state.media_replace.is_open()
        && !app.state.image_sequence.is_open()
        && !app.state.project_theme.open
        && !app.state.project_format.is_open()
        && app.state.quick_layout.is_none()
        && !app.training_review.is_open()
        && !app.timed_layout_review.is_open()
        && !app.screenshot_tutorial.is_open()
        && !app.custom_color.is_open()
        && !app.scene_package.is_open()
        && !app.scene_package.is_busy()
        && !app.transcription_review.is_busy()
        && !app.alignment_review.is_busy()
        && !app.automation.is_busy()
        && !app.state.show_preferences
        && !app.state.fullscreen_preview.is_open()
        && !app.state.recorder_region.is_open()
}
pub fn can_open(app: &EditorApp) -> bool {
    idle(app) && !app.shotlist.is_reviewing()
}
pub fn open(app: &mut EditorApp) {
    observe_document(app);
    if !can_open(app) {
        return;
    }
    app.shotlist.open = true;
    app.shotlist.association = Some((app.doc.editor.owner(), app.doc.instance_id()));
}
pub fn close(app: &mut EditorApp) {
    app.shotlist.open = false;
    app.shotlist.cancel();
}
pub fn selection_changed(app: &mut EditorApp) {
    app.shotlist.transition = Arc::new(());
    if app.shotlist.stamp.is_some() {
        app.shotlist.cancel();
        app.shotlist.status = "shotlist-stale";
    }
}

/// Opens the guide on a package that was chosen elsewhere, for example dropped
/// on the window. It is analyzed when the person asks for it, as any other.
pub fn open_path(app: &mut EditorApp, path: PathBuf) {
    open(app);
    select_path(app, path);
}

pub(super) fn select_path(app: &mut EditorApp, path: PathBuf) {
    observe_document(app);
    if !app.shotlist.open || app.shotlist.is_busy() || !idle(app) {
        return;
    }
    app.shotlist.cancel();
    app.shotlist.path = Some(path);
    app.shotlist.report = None;
    app.shotlist.status = "shotlist-idle";
}
pub(super) fn analyze(app: &mut EditorApp, ctx: &egui::Context) {
    update(app, ctx);
    if !app.shotlist.open || app.shotlist.is_busy() || !idle(app) {
        return;
    }
    let Some(path) = app.shotlist.path.clone() else {
        return;
    };
    let stamp = Stamp::capture(app);
    let review = &mut app.shotlist;
    review.candidate = None;
    review.report = None;
    *review.progress.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let progress = review.progress.clone();
    let cancel = Arc::new(AtomicBool::new(false));
    let signal = cancel.clone();
    let repaint = ctx.clone();
    let thread = std::thread::Builder::new()
        .name("shotlist-admission".into())
        .spawn(move || {
            let result = archive::read(&path, &signal, |p| {
                *progress.lock().unwrap_or_else(|e| e.into_inner()) = Some(p);
                repaint.request_repaint();
            })
            .map(Box::new);
            repaint.request_repaint();
            Outcome::Read(result)
        });
    match thread {
        Ok(thread) => {
            review.stamp = Some(stamp);
            review.worker = Some(Worker {
                cancel,
                thread: Some(thread),
            });
            review.status = "shotlist-analyzing";
        }
        Err(error) => fail(
            review,
            Report::blocked(Issue::error("IO-001", "", error.to_string())),
        ),
    }
}
pub(super) fn cancel(app: &mut EditorApp) {
    app.shotlist.cancel();
}

pub(super) fn decision(review: &Review, manifest: &super::manifest::Manifest) -> UpdateDecision {
    review
        .guides
        .iter()
        .find(|a| a.guide.manifest().project_ref == manifest.project_ref)
        .map_or(UpdateDecision::Separate, |a| a.guide.decision(manifest))
}

pub(super) fn confirm(app: &mut EditorApp, ctx: &egui::Context) {
    update(app, ctx);
    if app.shotlist.is_busy()
        || !app.shotlist.open
        || !idle(app)
        || !app.shotlist.stamp.as_ref().is_some_and(|s| s.current(app))
    {
        return;
    }
    let Some(candidate) = app.shotlist.candidate.take() else {
        return;
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let signal = cancel.clone();
    let repaint = ctx.clone();
    let thread = std::thread::Builder::new()
        .name("shotlist-confirm".into())
        .spawn(move || {
            let result = candidate.admitted.verify(&signal);
            repaint.request_repaint();
            Outcome::Verified(Box::new(candidate), result)
        });
    match thread {
        Ok(thread) => {
            app.shotlist.worker = Some(Worker {
                cancel,
                thread: Some(thread),
            });
            app.shotlist.status = "shotlist-verifying";
        }
        Err(error) => fail(
            &mut app.shotlist,
            Report::blocked(Issue::error("IO-001", "", error.to_string())),
        ),
    }
}

pub(super) fn clear(app: &mut EditorApp) {
    observe_document(app);
    if !idle(app) || app.shotlist.is_reviewing() {
        return;
    }
    let Some(index) = app.shotlist.selected else {
        return;
    };
    if index >= app.shotlist.guides.len() {
        return;
    }
    app.shotlist.guides.remove(index);
    app.shotlist.selected =
        (!app.shotlist.guides.is_empty()).then(|| index.min(app.shotlist.guides.len() - 1));
    app.shotlist.status = "shotlist-idle";
}

fn fail(review: &mut Review, report: Report) {
    review.candidate = None;
    review.stamp = None;
    review.status = "shotlist-refused";
    review.report = Some(report);
}
fn admit_candidate(review: &mut Review, admitted: archive::Admitted) {
    review.report = Some(admitted.manifest.report.clone());
    match decision(review, &admitted.manifest) {
        UpdateDecision::NoOp => {
            review.stamp = None;
            review.status = "shotlist-no-change";
        }
        UpdateDecision::Refused(reasons) => {
            let mut report = admitted.manifest.report.clone();
            for reason in reasons {
                report.push(Issue::error("B3-UPDATE", "", format!("{reason:?}")));
            }
            fail(review, report);
        }
        _ => {
            review.candidate = Some(Candidate {
                preview: Guide::new(Arc::new(admitted.manifest.clone())),
                admitted,
            });
            review.status = "shotlist-ready";
        }
    }
}
fn adopt(review: &mut Review, candidate: Candidate) {
    let Candidate { admitted, preview } = candidate;
    let existing = review
        .guides
        .iter()
        .position(|a| a.guide.manifest().project_ref == admitted.manifest.project_ref);
    if let Some(index) = existing {
        match review.guides[index]
            .guide
            .apply_confirmed(Arc::new(admitted.manifest.clone()))
        {
            UpdateDecision::Update(_) => {
                review.guides[index]._custody = admitted;
                review.selected = Some(index);
                review.status = "shotlist-adopted";
            }
            UpdateDecision::NoOp => review.status = "shotlist-no-change",
            _ => {
                fail(
                    review,
                    Report::blocked(Issue::error(
                        "B3-UPDATE",
                        "",
                        "The current guide changed before confirmation",
                    )),
                );
                return;
            }
        }
    } else if review.guides.len() < MAX_GUIDES {
        review.guides.push(Active {
            guide: preview,
            _custody: admitted,
        });
        review.selected = Some(review.guides.len() - 1);
        review.status = "shotlist-adopted";
    } else {
        fail(
            review,
            Report::blocked(Issue::refusal(
                "LIMIT-001",
                "",
                "Close a guide before admitting more than eight guides",
            )),
        );
        return;
    }
    review.stamp = None;
}

fn observe_document(app: &mut EditorApp) {
    if app
        .shotlist
        .association
        .as_ref()
        .is_some_and(|(owner, document)| {
            *owner != app.doc.editor.owner() || *document != app.doc.instance_id()
        })
    {
        app.shotlist.cancel();
        app.shotlist.guides.clear();
        app.shotlist.selected = None;
        app.shotlist.association = None;
        app.shotlist.open = false;
        app.shotlist.path = None;
        app.shotlist.report = None;
        app.shotlist.status = "shotlist-stale";
    }
}

pub fn update(app: &mut EditorApp, ctx: &egui::Context) {
    observe_document(app);
    let current = app.shotlist.stamp.as_ref().is_some_and(|s| s.current(app));
    if app.shotlist.stamp.is_some() && !current {
        app.shotlist.cancel();
        app.shotlist.status = "shotlist-stale";
    }
    let done = app
        .shotlist
        .worker
        .as_ref()
        .is_some_and(|w| w.thread.as_ref().is_some_and(|t| t.is_finished()));
    if done {
        let mut worker = app.shotlist.worker.take().expect("finished owned worker");
        let cancelled = worker.cancel.load(Ordering::Acquire);
        let outcome = worker.thread.take().expect("owned thread").join();
        if current && app.shotlist.open && !cancelled {
            match outcome {
                Ok(Outcome::Read(Ok(admitted))) => admit_candidate(&mut app.shotlist, *admitted),
                Ok(Outcome::Read(Err(report))) | Ok(Outcome::Verified(_, Err(report))) => {
                    fail(&mut app.shotlist, report)
                }
                Ok(Outcome::Verified(candidate, Ok(()))) => adopt(&mut app.shotlist, *candidate),
                Err(_) => fail(
                    &mut app.shotlist,
                    Report::blocked(Issue::error("IO-001", "", "Shotlist worker panicked")),
                ),
            }
        }
    }
    if app.shotlist.is_busy() {
        ctx.request_repaint_after(std::time::Duration::from_millis(30));
    }
}

#[cfg(all(test, windows))]
mod tests;
