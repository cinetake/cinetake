//! Review explicit stills before inserting ordinary editable timeline objects.
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};

use ct_engine::composition::{build_scene, scale_scene};
use ct_engine::scene_cache::SceneCache;
use ct_i18n::{tr, tr_args};
use ct_model::{ClipId, EditError, Project, Time};
use ct_render::ImageData;
use egui::{Context, Ui, vec2};

use crate::{EditorApp, canvas_render::CanvasRenderer, scoped_editor::EditorOwner};

mod build;
mod duplicate;
mod panel;
mod source;

use source::Source;

const MAX_STEPS: usize = 32;

#[derive(Clone)]
struct Step {
    source: Arc<Source>,
    duration: Time,
    label: String,
    focus: Option<[f32; 4]>,
    click: Option<Click>,
    dissolve: Time,
}

#[derive(Clone, Copy, PartialEq)]
struct Click {
    point: [f32; 2],
    at: Time,
}

impl Step {
    fn same_as(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.source, &other.source)
            && self.duration == other.duration
            && self.label == other.label
            && self.focus == other.focus
            && self.click == other.click
            && self.dissolve == other.dissolve
    }
}

#[derive(Default)]
pub struct Review {
    open: bool,
    steps: Vec<Step>,
    selected: usize,
    error: Option<String>,
    preview_time: Time,
    start: Time,
    stamp: Option<Stamp>,
    job: Option<Job>,
    preview: Option<Preview>,
}

struct Stamp {
    document: u64,
    path: Option<PathBuf>,
    owner: EditorOwner,
    epoch: u64,
    revision: u64,
    scope: Vec<ClipId>,
    selection: Vec<ClipId>,
}

impl Stamp {
    fn capture(app: &EditorApp) -> Self {
        Self {
            document: app.doc.instance_id(),
            path: app.doc.path.clone(),
            owner: app.doc.editor.owner(),
            epoch: app.doc.editor.identity_epoch(),
            revision: app.doc.editor.revision(),
            scope: app.doc.editor.path().to_vec(),
            selection: app.state.selection.clone(),
        }
    }

    fn current(&self, app: &EditorApp) -> bool {
        available(app)
            && self.document == app.doc.instance_id()
            && self.path == app.doc.path
            && self.owner == app.doc.editor.owner()
            && self.epoch == app.doc.editor.identity_epoch()
            && self.revision == app.doc.editor.revision()
            && self.scope == app.doc.editor.path()
            && self.selection == app.state.selection
    }
}

struct Job {
    cancel: Arc<AtomicBool>,
    worker: Option<JoinHandle<Result<Vec<Arc<Source>>, String>>>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        // Closing the review keeps the job until it retires. Only application
        // teardown can reach this join while the worker is still running.
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn available(app: &EditorApp) -> bool {
    cfg!(windows)
        && !app.is_focused_scope_locked()
        && !app.has_open_live_edit()
        && !app.is_dragging_edit()
        && !app.is_recorder_open()
        && !app.is_placing_recording()
        && !app.is_placing_narration()
        && !app.recording_recovery_open()
        && !app.automation.is_busy()
        && app.state.pending.is_none()
        && app.state.export_dialog.is_none()
        && app.state.export_run.is_none()
        && app.state.batch_export.is_none()
        && !app.state.project_package.is_busy()
        && !app.state.media_replace.is_open()
        && !app.state.image_sequence.is_open()
        && app.state.canvas.cursor_edit.is_none()
        && !app.state.project_format.is_open()
        && app.state.quick_layout.is_none()
        && !app.state.fullscreen_preview.is_open()
        && !app.state.recorder_region.is_open()
        && !app.transcription_review.is_busy()
        && !app.alignment_review.is_busy()
        && !app.timed_layout_review.is_open()
        && !app.training_review.is_open()
}

pub(crate) fn enabled(app: &EditorApp) -> bool {
    available(app) && !app.screenshot_tutorial.open && !app.screenshot_tutorial.busy()
}

pub(crate) fn open(app: &mut EditorApp) {
    if enabled(app) {
        app.screenshot_tutorial = Review {
            open: true,
            start: app.state.playhead,
            stamp: Some(Stamp::capture(app)),
            ..Default::default()
        };
    }
}

pub(crate) fn selection_changed(app: &mut EditorApp) {
    app.screenshot_tutorial.invalidate();
}

/// Supplies the exact explicit picker result. Also used by generated app fixtures.
pub fn submit_paths(app: &mut EditorApp, paths: Vec<PathBuf>, ctx: &Context) {
    if app.screenshot_tutorial.current(app) {
        app.screenshot_tutorial.add_paths(paths, ctx);
    }
}

pub(crate) fn show_window(app: &mut EditorApp, ctx: &Context) {
    let mut review = std::mem::take(&mut app.screenshot_tutorial);
    review.poll(app, ctx);
    if review.open {
        panel::show(ctx, app, &mut review);
    }
    if !review.open {
        review.clear_draft();
    }
    app.screenshot_tutorial = review;
}

fn error_message(details: String) -> String {
    tr_args("tutorial-error", &[("details", details.into())])
}

impl Review {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    fn can_add(&self) -> bool {
        self.open && self.stamp.is_some() && !self.busy() && self.steps.len() < MAX_STEPS
    }

    fn current(&self, app: &EditorApp) -> bool {
        self.open && self.stamp.as_ref().is_some_and(|stamp| stamp.current(app))
    }

    fn invalidate(&mut self) {
        if self.open {
            self.clear_draft();
            self.error = Some(tr("tutorial-stale"));
        }
    }

    fn clear_draft(&mut self) {
        if let Some(job) = &self.job {
            job.cancel.store(true, Ordering::Relaxed);
        }
        self.stamp = None;
        self.steps.clear();
        self.selected = 0;
        self.preview = None;
    }

    fn add_paths(&mut self, paths: Vec<PathBuf>, ctx: &Context) {
        if paths.is_empty() || !self.can_add() {
            return;
        }
        if paths.len() > MAX_STEPS.saturating_sub(self.steps.len()) {
            self.error = Some(error_message(format!("Maximum {MAX_STEPS} steps")));
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let repaint = ctx.clone();
        match thread::Builder::new()
            .name("ct-tutorial-stills".into())
            .spawn(move || {
                let result = paths
                    .into_iter()
                    .map(|path| source::load(path, &worker_cancel))
                    .collect();
                repaint.request_repaint();
                result
            }) {
            Ok(worker) => {
                self.error = None;
                self.job = Some(Job {
                    cancel,
                    worker: Some(worker),
                });
            }
            Err(error) => self.error = Some(error_message(error.to_string())),
        }
    }

    fn poll(&mut self, app: &EditorApp, ctx: &Context) {
        if self.open && self.stamp.is_some() && !self.current(app) {
            self.invalidate();
        }
        if !self
            .job
            .as_ref()
            .and_then(|job| job.worker.as_ref())
            .is_some_and(JoinHandle::is_finished)
        {
            if self.busy() {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
            return;
        }
        let mut job = self.job.take().expect("finished job");
        let result = job.worker.take().expect("finished worker").join();
        if !self.current(app) || job.cancel.load(Ordering::Relaxed) {
            return;
        }
        match result {
            Ok(Ok(sources)) => {
                self.selected = self.steps.len();
                self.preview_time = self
                    .steps
                    .iter()
                    .map(|step| step.duration)
                    .fold(Time::ZERO, |a, b| a + b);
                self.steps.extend(sources.into_iter().map(|source| Step {
                    source,
                    duration: Time::from_seconds(3.0),
                    label: String::new(),
                    focus: None,
                    click: None,
                    dissolve: Time::ZERO,
                }));
            }
            Ok(Err(details)) => self.error = Some(error_message(details)),
            Err(_) => self.error = Some(tr("tutorial-unavailable")),
        }
    }

    fn can_apply(&self, app: &EditorApp) -> bool {
        !self.busy() && self.current(app) && build::validate(&self.steps, self.start).is_ok()
    }

    fn apply(&mut self, app: &mut EditorApp) {
        if self.busy() || !self.current(app) {
            return;
        }
        let validate = || {
            build::validate(&self.steps, self.start)?;
            self.steps
                .iter()
                .try_for_each(|step| step.source.validate())
        };
        if let Err(details) = validate() {
            self.error = Some(error_message(details));
            return;
        }
        app.finish_live_edit();
        if !self.current(app) {
            self.invalidate();
            return;
        }
        let mut error = None;
        let was_empty = app.project().timeline.end() == Time::ZERO;
        let reserved = app.media.reservations_for(app.doc.root_project());
        let ids = app.edit("Insert screenshot tutorial", |project| {
            project.reserve_media_ids(&reserved);
            build::insert(project, &self.steps, self.start).map_err(|details| {
                error = Some(details);
                EditError::InvalidTime
            })
        });
        if let Some(ids) = ids {
            let track = ids.first().and_then(|id| app.project().timeline.find(*id));
            app.set_selection(ids);
            if let Some(track) = track {
                app.state.focused_track = track.track;
            }
            app.state.timeline.range = None;
            if was_empty {
                app.state.timeline.request_fit();
            }
            app.media.observe_project(app.doc.root_project());
            self.open = false;
            self.clear_draft();
        } else {
            self.error = Some(error.map_or_else(|| tr("tutorial-unavailable"), error_message));
        }
    }

    fn effective_dissolve(&self, index: usize) -> Option<Time> {
        self.preview
            .as_ref()
            .filter(|preview| preview.matches(&self.steps))?
            .project
            .timeline
            .tracks
            .first()?
            .transition_between(index)
            .map(|transition| transition.duration)
    }

    fn show_preview(&mut self, ui: &mut Ui, app: &EditorApp) {
        if self.steps.is_empty() {
            return;
        }
        if !self
            .preview
            .as_ref()
            .is_some_and(|preview| preview.matches(&self.steps))
        {
            self.preview = Preview::new(&self.steps, app, self.start).ok();
        }
        if let Some(preview) = &mut self.preview {
            preview.show(ui, self.preview_time);
        }
    }
}

struct Preview {
    steps: Vec<Step>,
    /// Local composition insertion time; the review slider stays relative.
    start: Time,
    project: Project,
    frames: BTreeMap<ClipId, ImageData>,
    renderer: Option<CanvasRenderer>,
    cache: SceneCache,
}

impl Preview {
    fn new(steps: &[Step], app: &EditorApp, start: Time) -> Result<Self, String> {
        let mut project = Project::default();
        project.settings = app.project().settings.clone();
        project.settings.watermark = None;
        // The focused composition owns this camera. Ancestor group transforms
        // and surrounding layers stay outside the isolated tutorial preview.
        project.timeline.camera = app.project().timeline.camera.clone();
        project.timeline.tracks.clear();
        build::insert(&mut project, steps, start)?;
        let frames = project.timeline.tracks[0]
            .clips
            .iter()
            .zip(steps)
            .map(|(clip, step)| (clip.id, step.source.image.clone()))
            .collect();
        Ok(Self {
            steps: steps.to_vec(),
            start,
            project,
            frames,
            renderer: app.canvas_renderer.as_ref().map(CanvasRenderer::fork),
            cache: SceneCache::new(),
        })
    }

    fn matches(&self, steps: &[Step]) -> bool {
        self.steps.len() == steps.len() && self.steps.iter().zip(steps).all(|(a, b)| a.same_as(b))
    }

    fn show(&mut self, ui: &mut Ui, time: Time) {
        let Some(renderer) = &mut self.renderer else {
            ui.label(tr("canvas-no-gpu"));
            return;
        };
        let [width, height] = self.project.settings.canvas.map(|edge| edge.max(1) as f32);
        let scale = (ui.available_width() / width)
            .min(260.0 / height)
            .max(0.001);
        let size = vec2(width * scale, height * scale);
        let pixels = size * ui.ctx().pixels_per_point();
        let target = [
            pixels.x.round().max(1.0) as u32,
            pixels.y.round().max(1.0) as u32,
        ];
        // insert validates the absolute end; only the slider offset is clamped.
        let duration = self.project.timeline.end() - self.start;
        let time = self.start + time.clamp(Time::ZERO, duration - Time(1));
        let scene = build_scene(
            &self.project,
            time,
            target[0] as f32 / width,
            &mut self.cache,
            |id| self.frames.get(&id).cloned(),
        );
        let texture = renderer.render(&scale_scene(scene, target));
        let response = ui.image((texture, size));
        crate::ui::widgets::accessible_name(&response, &tr("tutorial-preview"));
    }
}
