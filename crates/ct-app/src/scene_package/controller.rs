use super::{prepare, preview::Preview, publication};
use crate::{EditorApp, scoped_editor::EditorOwner};
use ct_i18n::tr;
use ct_model::{ClipId, Project, Time};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};

#[derive(Default)]
pub(super) struct Form {
    pub store: Option<PathBuf>,
    pub initialize: bool,
    pub destination: Option<PathBuf>,
    pub marked_range: bool,
    pub title: String,
    pub language: String,
    pub rights: super::manifest::Rights,
    pub provenance: super::manifest::Provenance,
    pub disclosure: super::manifest::Disclosure,
    pub assertion_name: String,
    pub synthetic_reason: String,
    pub reviewer_name: String,
    pub license_text: String,
    pub reviewed: bool,
}

pub struct Review {
    pub(super) open: bool,
    pub(super) form: Form,
    stamp: Option<Stamp>,
    transition: Arc<()>,
    pub(super) ready: Option<prepare::Prepared>,
    pub(super) preview: Option<Preview>,
    worker: Option<Worker>,
    pub(super) status: &'static str,
    pub(super) error: Option<String>,
    pub(super) progress: Arc<std::sync::Mutex<String>>,
    pub(super) package_id: String,
    pub(super) created_at: String,
    pub(super) published: Option<PathBuf>,
}
impl Default for Review {
    fn default() -> Self {
        Self {
            open: false,
            form: Form::default(),
            stamp: None,
            transition: Arc::new(()),
            ready: None,
            preview: None,
            worker: None,
            status: "scene-package-idle",
            error: None,
            progress: Default::default(),
            package_id: String::new(),
            created_at: String::new(),
            published: None,
        }
    }
}
impl Review {
    pub fn is_open(&self) -> bool {
        self.open
    }
    pub fn is_busy(&self) -> bool {
        self.worker.is_some()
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
    project: Arc<Project>,
}
impl Stamp {
    fn capture(app: &EditorApp, transition: Arc<()>) -> Self {
        Self {
            owner: app.doc.editor.owner(),
            document: app.doc.instance_id(),
            epoch: app.doc.editor.identity_epoch(),
            revision: app.doc.editor.revision(),
            path: app.doc.path.clone(),
            focus: app.doc.editor.path().to_vec(),
            selection: app.state.selection.clone(),
            range: app.state.timeline.range,
            transition,
            project: Arc::new(app.root_project().clone()),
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
            && Arc::ptr_eq(&self.transition, &app.scene_package.transition)
            && self.project.as_ref() == app.root_project()
            && !app.has_open_live_edit()
            && !app.is_dragging_edit()
            && !app.is_recorder_open()
            && !app.is_placing_recording()
            && !app.is_placing_narration()
    }
}

pub fn can_open(app: &EditorApp) -> bool {
    cfg!(windows)
        && !app.takes.is_reviewing()
        && !app.shotlist.is_reviewing()
        && !app.scene_package.open
        && !app.scene_package.is_busy()
        && app.doc.editor.path().is_empty()
        && app.root_project().timeline.end() > Time::ZERO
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
        && !app.transcription_review.is_busy()
        && !app.alignment_review.is_busy()
        && !app.automation.is_busy()
        && !app.state.show_preferences
        && !app.state.fullscreen_preview.is_open()
        && !app.state.recorder_region.is_open()
}

pub fn open(app: &mut EditorApp) {
    if !can_open(app) {
        return;
    }
    app.player.pause();
    if let Some(p) = &mut app.preview {
        p.player_mut().pause();
    }
    let transition = Arc::new(());
    let stamp = Stamp::capture(app, transition.clone());
    app.scene_package = Review {
        open: true,
        form: Form {
            title: app.doc.name(),
            marked_range: app.state.timeline.range.is_some(),
            ..Default::default()
        },
        stamp: Some(stamp),
        transition,
        ..Default::default()
    };
}

pub fn close(app: &mut EditorApp) {
    let review = &mut app.scene_package;
    review.open = false;
    review.cancel();
    review.stamp = None;
    review.ready = None;
    review.preview = None;
}
pub fn selection_changed(app: &mut EditorApp) {
    app.scene_package.transition = Arc::new(());
    if app.scene_package.open {
        app.scene_package.cancel();
    }
}
impl Review {
    pub(super) fn cancel(&mut self) {
        if let Some(worker) = &self.worker {
            worker.cancel.store(true, Ordering::Release);
        }
        self.status = "scene-package-cancelled";
    }
}

pub fn update(app: &mut EditorApp, ctx: &egui::Context) {
    let current = app
        .scene_package
        .stamp
        .as_ref()
        .is_some_and(|s| s.current(app));
    if app.scene_package.open && !current {
        let review = &mut app.scene_package;
        review.cancel();
        review.ready = None;
        review.preview = None;
        review.status = "scene-package-stale";
    }
    let done = app
        .scene_package
        .worker
        .as_ref()
        .is_some_and(|w| w.thread.as_ref().is_some_and(|t| t.is_finished()));
    if done {
        let mut worker = app
            .scene_package
            .worker
            .take()
            .expect("finished owned worker");
        let cancelled = worker.cancel.load(Ordering::Acquire);
        let outcome = worker.thread.take().expect("owned thread").join();
        let review = &mut app.scene_package;
        match outcome {
            Ok(Outcome::Prepared(Ok(prepared))) if current && review.open && !cancelled => {
                review.status = if prepared.reused {
                    "scene-package-reused"
                } else {
                    "scene-package-ready"
                };
                review.form.initialize = false;
                review.ready = Some(*prepared);
            }
            Ok(Outcome::Published {
                prepared,
                result,
                destination,
            }) => {
                // A completed atomic publication is not deleted after a late Close/cancel.
                if result.is_ok() {
                    review.published = Some(destination);
                }
                if current && review.open && !cancelled {
                    review.ready = Some(*prepared);
                    match result {
                        Ok(()) => review.status = "scene-package-saved",
                        Err(e) => {
                            review.error = Some(e);
                            review.status = "scene-package-failed";
                        }
                    }
                }
            }
            Ok(Outcome::Prepared(Err(error))) if current && review.open && !cancelled => {
                review.status = "scene-package-failed";
                review.error = Some(error);
            }
            Err(_) if review.open => {
                review.status = "scene-package-failed";
                review.error = Some(tr("scene-package-worker-failed"));
            }
            _ => {}
        }
    }
    if let Some(preview) = &mut app.scene_package.preview {
        preview.update(ctx);
    }
    if app.scene_package.is_busy() {
        ctx.request_repaint_after(std::time::Duration::from_millis(30));
    }
}

struct Worker {
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<Outcome>>,
}
enum Outcome {
    Prepared(Result<Box<prepare::Prepared>, String>),
    Published {
        prepared: Box<prepare::Prepared>,
        result: Result<(), String>,
        destination: PathBuf,
    },
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

pub(super) fn start(app: &mut EditorApp, ctx: &egui::Context) {
    update(app, ctx);
    if app.scene_package.is_busy()
        || !app.scene_package.open
        || !app
            .scene_package
            .stamp
            .as_ref()
            .is_some_and(|s| s.current(app))
    {
        return;
    }
    let Some(store_path) = app.scene_package.form.store.clone() else {
        return;
    };
    let project = app.root_project().clone();
    let range = if app.scene_package.form.marked_range {
        let Some(range) = app.state.timeline.range else {
            return;
        };
        range
    } else {
        (Time::ZERO, project.timeline.end())
    };
    let job = ct_engine::export::ExportJob {
        path: PathBuf::new(),
        range,
        size: project.settings.canvas,
        frame_rate: project.settings.frame_rate,
        captions: ct_engine::captions::CaptionExport::BurnIn,
        fit: ct_engine::export::OutputFit::Contain,
        mux: ct_media::MuxOptions {
            container: ct_media::Container::Mp4,
            fast_start: false,
        },
        // Exact root chapters are retained in the manifest, without a native
        // millisecond chapter track changing the output's precise AV clocks.
        chapters: false,
        kind: ct_engine::export::ExportKind::Video {
            encoder: "libx264".into(),
            rate: ct_media::RateControl::Quality(18),
            preset: Some("veryfast".into()),
            keyframe_interval: None,
            audio: Some(ct_media::AudioSettings {
                encoder: "aac".into(),
                sample_rate: 48_000,
                channels: 2,
                bitrate: Some(192_000),
            }),
            passes: ct_engine::export::PassMode::Single,
            software_fallback: None,
        },
        mark_synthetic: true,
    };
    let gpu = match app
        .canvas_renderer
        .as_ref()
        .map(|r| Ok(r.gpu_context()))
        .unwrap_or_else(ct_render::headless_device)
    {
        Ok(gpu) => Arc::new(gpu),
        Err(error) => {
            app.scene_package.error = Some(error.to_string());
            return;
        }
    };
    let request = prepare::PrepareRequest {
        project,
        job,
        language: app.settings.effective_language(),
        store_path,
        initialize_store: app.scene_package.form.initialize,
        gpu,
    };
    let review = &mut app.scene_package;
    review.preview = None;
    review.ready = None;
    review.error = None;
    review.published = None;
    review.form.reviewed = false;
    match publication::identity() {
        Ok((id, at)) => {
            review.package_id = id;
            review.created_at = at;
        }
        Err(e) => {
            review.error = Some(e.to_string());
            return;
        }
    }
    let cancel = Arc::new(AtomicBool::new(false));
    let signal = cancel.clone();
    let progress = review.progress.clone();
    let repaint = ctx.clone();
    match std::thread::Builder::new()
        .name("scene-recording-prepare".into())
        .spawn(move || {
            let result = prepare::prepare(request, &signal, |p| {
                *progress.lock().unwrap_or_else(|e| e.into_inner()) = format!("{p:?}");
                repaint.request_repaint();
            })
            .map(Box::new)
            .map_err(|e| e.to_string());
            repaint.request_repaint();
            Outcome::Prepared(result)
        }) {
        Ok(thread) => {
            review.worker = Some(Worker {
                cancel,
                thread: Some(thread),
            });
            review.status = "scene-package-preparing";
        }
        Err(e) => {
            review.status = "scene-package-failed";
            review.error = Some(e.to_string());
        }
    }
}

pub(super) fn publish(app: &mut EditorApp, ctx: &egui::Context) {
    update(app, ctx);
    if app.scene_package.is_busy()
        || !app.scene_package.form.reviewed
        || app.scene_package.published.is_some()
        || !app
            .scene_package
            .stamp
            .as_ref()
            .is_some_and(|s| s.current(app))
    {
        return;
    }
    let review = &mut app.scene_package;
    let Some(destination) = review.form.destination.clone() else {
        return;
    };
    let Some(ready) = review.ready.as_ref() else {
        return;
    };
    let spec = match publication::spec(ready, &review.form, &review.package_id, &review.created_at)
    {
        Ok(spec) => spec,
        Err(e) => {
            review.error = Some(e.to_string());
            return;
        }
    };
    let mut prepared = Box::new(review.ready.take().expect("checked"));
    review.preview = None;
    let license = review
        .form
        .rights
        .license_attached
        .then(|| review.form.license_text.clone());
    let cancel = Arc::new(AtomicBool::new(false));
    let signal = cancel.clone();
    let repaint = ctx.clone();
    let target = destination.clone();
    match std::thread::Builder::new()
        .name("scene-recording-publish".into())
        .spawn(move || {
            let result =
                publication::publish(&target, &mut prepared, &spec, license.as_deref(), &signal)
                    .map_err(|e| e.to_string());
            repaint.request_repaint();
            Outcome::Published {
                prepared,
                result,
                destination: target,
            }
        }) {
        Ok(thread) => {
            review.worker = Some(Worker {
                cancel,
                thread: Some(thread),
            });
            review.status = "scene-package-publishing";
            review.error = None;
        }
        Err(e) => {
            review.error = Some(e.to_string());
            review.status = "scene-package-failed";
        }
    }
}

#[cfg(test)]
mod tests;
