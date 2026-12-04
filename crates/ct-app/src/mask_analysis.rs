//! Background removal analysis (V7): computes the masks of the source spans clips
//! show, one at a time on a worker, and keeps the finished ones for preview and export.
//!
//! A job reads the model file once and uses exactly the bytes whose size and SHA-256
//! it checked. Its mask is stored in the media cache like a preview proxy (budget,
//! reader lease, atomic publication) and keyed by the source file, the stream, the
//! span and the model, so a later request for the same span is a cache hit. A result
//! is taken over only while its document, media item and cache are still the ones
//! it was computed for; otherwise it is dropped and the cache keeps the files.
//! Analysis never changes the project, its history or the settings.
//!
//! Every clip that removes its background is queued on its own (see [`update`]): a
//! trimmed or moved clip asks for its new span, which a cached mask may already
//! hold. A failed or cancelled span is not retried until the person asks.
use std::collections::VecDeque;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::thread::JoinHandle;

use ct_engine::background_masks::{BackgroundMasks, MaskBinding};
use ct_media::proxy::{ProxyError, Span};
use ct_model::{Clip, ClipId, Project, Time};
use sha2::{Digest, Sha256};

use crate::EditorApp;
use crate::background_model::Mismatch;
use crate::media_cache::MediaCache;
use crate::media_cache::proxy::{Failure as CacheFailure, Ready};
use crate::model_fetch::Pin;

/// Decoding starts this long before a span, so the model's recurrent state has
/// settled on the person by the span's first picture.
pub(crate) const LEAD: Time = Time::from_millis(1_000);

/// One coverage byte per pixel for consecutive pictures of a video, in order.
pub(crate) trait Segmenter: Send {
    fn alpha(&mut self, rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String>;
}

/// Builds a segmenter from the checked model bytes.
pub(crate) type Factory = Arc<dyn Fn(Vec<u8>) -> Box<dyn Segmenter> + Send + Sync>;

/// The pinned RVM model through tract, built for the size of the first picture.
struct Rvm {
    model: Vec<u8>,
    built: Option<ct_segment::Rvm>,
}

impl Segmenter for Rvm {
    fn alpha(&mut self, rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
        if self
            .built
            .as_ref()
            .is_none_or(|rvm| rvm.size() != (width, height))
        {
            self.built =
                Some(ct_segment::Rvm::new(&self.model, width, height).map_err(|e| e.to_string())?);
        }
        let rvm = self.built.as_mut().expect("built segmenter");
        rvm.alpha(rgba).map_err(|e| e.to_string())
    }
}

fn rvm() -> Factory {
    Arc::new(|model| Box::new(Rvm { model, built: None }))
}

/// The pictures of one media stream a clip shows.
#[derive(Clone)]
pub(crate) struct Request {
    pub(crate) source: crate::proxies::Request,
    pub(crate) stream: usize,
    pub(crate) span: Range<Time>,
}

impl Request {
    fn same_target(&self, other: &Self) -> bool {
        self.source.document == other.source.document
            && self.source.media == other.source.media
            && self.source.generation == other.source.generation
            && self.stream == other.stream
            && self.span == other.span
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Failure {
    /// No model is set up.
    NoModel,
    /// The model file set up is missing or changed.
    Model(Mismatch),
    /// The media cache refused, the source could not be read or analysed, or the
    /// job was cancelled.
    Cache(CacheFailure),
    /// The document, media item or cache changed while the job ran.
    Stale,
}

impl Failure {
    /// Why, in the person's words.
    pub(crate) fn message(&self) -> String {
        use ct_i18n::tr;
        match self {
            Self::NoModel => tr("fx-bgr-status-no-model"),
            Self::Model(mismatch) => mismatch.message(),
            Self::Cache(CacheFailure::Disabled) => tr("fx-bgr-status-no-cache"),
            Self::Cache(CacheFailure::Budget) => tr("fx-bgr-failure-budget"),
            Self::Cache(CacheFailure::Cancelled) => tr("fx-bgr-failure-cancelled"),
            Self::Cache(CacheFailure::Busy | CacheFailure::Stale) | Self::Stale => {
                tr("fx-bgr-failure-busy")
            }
            Self::Cache(CacheFailure::WorkerFailed) => tr("fx-bgr-failure-worker"),
            Self::Cache(CacheFailure::Storage(text) | CacheFailure::Generation(text)) => {
                text.clone()
            }
        }
    }
}

struct Job {
    request: Request,
    cancel: Arc<AtomicBool>,
    /// Source time (ticks) of the last picture analysed.
    reached: Arc<AtomicI64>,
    /// Cache configuration the job was started with.
    epoch: Option<u64>,
    handle: JoinHandle<Result<Ready, Failure>>,
}

pub(crate) struct Analysis {
    queue: VecDeque<Request>,
    job: Option<Job>,
    done: Vec<(Request, MaskBinding)>,
    masks: Rc<BackgroundMasks>,
    /// The last job's failure, until a job succeeds.
    failure: Option<Failure>,
    /// Spans that failed or were cancelled, with why; not retried automatically.
    failed: Vec<(Request, Failure)>,
    factory: Factory,
    /// The model pin checked before each job; tests replace it.
    pin: Pin,
}

impl Default for Analysis {
    fn default() -> Self {
        Self {
            queue: VecDeque::new(),
            job: None,
            done: Vec::new(),
            masks: Rc::new(BackgroundMasks::none()),
            failure: None,
            failed: Vec::new(),
            factory: rvm(),
            pin: crate::background_model::model_pin(),
        }
    }
}

impl Drop for Analysis {
    fn drop(&mut self) {
        // Detach: the worker owns its decoders and the cache's staging cleanup.
        self.cancel_all();
    }
}

impl Analysis {
    /// The masks finished so far, for preview and export.
    pub(crate) fn masks(&self) -> Rc<BackgroundMasks> {
        Rc::clone(&self.masks)
    }

    pub(crate) fn busy(&self) -> bool {
        self.job.is_some() || !self.queue.is_empty()
    }

    /// The last job's failure, until a job succeeds.
    #[cfg(test)]
    pub(crate) fn failure(&self) -> Option<&Failure> {
        self.failure.as_ref()
    }

    /// How far the running job is, in 0..=1, with the number of jobs waiting.
    pub(crate) fn progress(&self) -> Option<(f32, usize)> {
        let job = self.job.as_ref()?;
        Some((self.fraction(job), self.queue.len()))
    }

    /// Whether a mask of `request`'s span is finished, running or waiting.
    fn known(&self, request: &Request) -> bool {
        self.done.iter().any(|(done, _)| done.same_target(request))
            || self
                .job
                .as_ref()
                .is_some_and(|job| job.request.same_target(request))
            || self.queue.iter().any(|queued| queued.same_target(request))
    }

    /// Queues `request` unless its mask is already finished, running or waiting.
    pub(crate) fn enqueue(&mut self, request: Request) -> bool {
        if request.span.is_empty() || self.known(&request) {
            return false;
        }
        self.queue.push_back(request);
        true
    }

    /// Stops the running job and forgets the waiting ones; neither is retried until
    /// the person asks. Finished masks stay.
    pub(crate) fn cancel_all(&mut self) {
        let cancelled = Failure::Cache(CacheFailure::Cancelled);
        for request in std::mem::take(&mut self.queue) {
            self.fail(request, cancelled.clone());
        }
        if let Some(job) = &self.job {
            job.cancel.store(true, Ordering::Release);
        }
    }

    fn fail(&mut self, request: Request, failure: Failure) {
        self.failed
            .retain(|(known, _)| !known.same_target(&request));
        self.failed.push((request, failure.clone()));
        self.failure = Some(failure);
    }

    fn failure_of(&self, request: &Request) -> Option<&Failure> {
        self.failed
            .iter()
            .find(|(known, _)| known.same_target(request))
            .map(|(_, failure)| failure)
    }

    /// What is known about the mask of `request`.
    fn status_of(&self, request: &Request) -> ClipMask {
        if self.done.iter().any(|(done, _)| done.same_target(request)) {
            ClipMask::Ready
        } else if let Some(job) = self
            .job
            .as_ref()
            .filter(|job| job.request.same_target(request))
        {
            ClipMask::Running(self.fraction(job))
        } else if let Some(failure) = self.failure_of(request) {
            ClipMask::Failed(failure.clone())
        } else {
            ClipMask::Waiting
        }
    }

    fn fraction(&self, job: &Job) -> f32 {
        let from = (job.request.span.start - LEAD).max(Time::ZERO).ticks();
        let to = job.request.span.end.ticks();
        let reached = job.reached.load(Ordering::Relaxed);
        if to > from {
            ((reached - from) as f64 / (to - from) as f64).clamp(0.0, 1.0) as f32
        } else {
            0.0
        }
    }

    fn rebuild(&mut self) {
        let bindings = self.done.iter().map(|(_, binding)| binding.clone());
        // Spans are unique per target; equal spans of a changed media item were
        // dropped as stale before.
        self.masks = Rc::new(BackgroundMasks::new(bindings).unwrap_or_default());
    }

    fn start(&mut self, cache: MediaCache, model: PathBuf, repaint: Arc<dyn Fn() + Send + Sync>) {
        let Some(request) = self.queue.pop_front() else {
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let reached = Arc::new(AtomicI64::new(request.span.start.ticks()));
        let epoch = cache.proxy_epoch();
        let (job_request, job_cancel, job_reached) =
            (request.clone(), Arc::clone(&cancel), Arc::clone(&reached));
        let (factory, pin) = (Arc::clone(&self.factory), self.pin.clone());
        let worker = std::thread::Builder::new()
            .name("ct-background-mask".into())
            .spawn(move || {
                let result = analyze(
                    &cache,
                    &job_request,
                    &model,
                    &pin,
                    &*factory,
                    &job_cancel,
                    &job_reached,
                );
                repaint();
                result
            });
        match worker {
            Ok(handle) => {
                self.job = Some(Job {
                    request,
                    cancel,
                    reached,
                    epoch,
                    handle,
                });
            }
            Err(error) => {
                self.failure = Some(Failure::Cache(CacheFailure::Storage(error.to_string())));
            }
        }
    }
}

/// Runs on the worker: checks the model, then computes or finds the cached mask.
fn analyze(
    cache: &MediaCache,
    request: &Request,
    model: &std::path::Path,
    pin: &Pin,
    factory: &(dyn Fn(Vec<u8>) -> Box<dyn Segmenter> + Send + Sync),
    cancel: &AtomicBool,
    reached: &AtomicI64,
) -> Result<Ready, Failure> {
    let bytes = crate::background_model::read_pin(model, pin).map_err(Failure::Model)?;
    let identity: [u8; 32] = Sha256::digest(&bytes).into();
    let mut segmenter = factory(bytes);
    let span = Span {
        start: request.span.start,
        end: request.span.end,
        lead: LEAD,
    };
    cache
        .background_mask(
            &request.source.path,
            &request.source.info,
            request.stream,
            span,
            identity,
            request.source.refresh.as_ref(),
            &|| cancel.load(Ordering::Acquire),
            |progress| reached.store(progress.source_time.ticks(), Ordering::Relaxed),
            |frame| {
                let alpha = segmenter
                    .alpha(&frame.rgba, frame.width, frame.height)
                    .map_err(|error| {
                        ProxyError::Media(ct_media::MediaError::Unsupported(format!(
                            "background removal model: {error}"
                        )))
                    })?;
                if alpha.len() != frame.width as usize * frame.height as usize {
                    return Err(ProxyError::Unsupported("mask size"));
                }
                for (pixel, value) in frame.rgba.as_chunks_mut::<4>().0.iter_mut().zip(alpha) {
                    *pixel = [value, value, value, 255];
                }
                Ok(())
            },
        )
        .map_err(Failure::Cache)
}

/// The request for the mask of clip `id` in the focused timeline, if it is a moving
/// picture of a ready media item.
pub(crate) fn request_for(app: &EditorApp, id: ClipId) -> Option<Request> {
    let project = app.project();
    let at = project.timeline.find(id)?;
    request_of(
        app,
        project,
        &project.timeline.tracks[at.track].clips[at.index],
    )
}

/// The request for the mask of `clip` of `project` (a timeline of this document).
fn request_of(app: &EditorApp, project: &Project, clip: &Clip) -> Option<Request> {
    let ct_model::ClipSource::Media {
        media,
        video_stream,
        ..
    } = clip.source
    else {
        return None;
    };
    let source = app.media.proxy_request(app.doc.instance_id(), media)?;
    if source.info.is_still_image {
        return None;
    }
    let stream = video_stream.or_else(|| source.info.video.first().map(|video| video.index))?;
    source.info.video_stream(stream)?;
    let span = ct_engine::background_masks::source_span(project, clip)?;
    Some(Request {
        source,
        stream,
        span,
    })
}

fn current(app: &EditorApp, request: &Request) -> bool {
    request
        .source
        .is_current(app.doc.instance_id(), &app.media, app.root_project())
}

/// Collects a finished job, drops masks and waiting requests that no longer belong
/// to the document, and starts the next waiting job when a model is set up.
pub(crate) fn update(app: &mut EditorApp, ctx: &egui::Context) {
    // Masks of a replaced media item or another document stop being used.
    let keep: Vec<bool> = app
        .mask_analysis
        .done
        .iter()
        .map(|(request, _)| current(app, request))
        .collect();
    if keep.contains(&false) {
        let mut keep = keep.into_iter();
        app.mask_analysis
            .done
            .retain(|_| keep.next().unwrap_or(false));
        app.mask_analysis.rebuild();
    }

    if app
        .mask_analysis
        .job
        .as_ref()
        .is_some_and(|job| job.handle.is_finished())
    {
        let job = app.mask_analysis.job.take().expect("finished job");
        let result = job
            .handle
            .join()
            .unwrap_or_else(|_| Err(Failure::Cache(CacheFailure::WorkerFailed)));
        let fresh = current(app, &job.request)
            && job.epoch.is_some()
            && app.media.proxy_cache().proxy_epoch() == job.epoch;
        let analysis = &mut app.mask_analysis;
        match result {
            // A stale request is not retried as such; its clip asks again for the
            // current media item.
            Ok(_) if !fresh => analysis.failure = Some(Failure::Stale),
            Ok(ready) => {
                let binding = MaskBinding::new(
                    job.request.source.path.clone(),
                    job.request.stream,
                    ready.path,
                    ready.index,
                    job.request.span.clone(),
                    ready.lease,
                );
                match binding {
                    Ok(binding) => {
                        analysis.done.push((job.request, binding));
                        analysis.rebuild();
                        analysis.failure = None;
                    }
                    Err(error) => {
                        let failure = Failure::Cache(CacheFailure::Generation(error.to_string()));
                        analysis.fail(job.request, failure);
                    }
                }
            }
            Err(failure) if fresh => analysis.fail(job.request, failure),
            Err(failure) => analysis.failure = Some(failure),
        }
        ctx.request_repaint();
    }

    ensure(app);
    if app.mask_analysis.job.is_some() {
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        return;
    }
    // Waiting requests of another document or a replaced media item are dropped.
    let keep: Vec<bool> = app
        .mask_analysis
        .queue
        .iter()
        .map(|request| current(app, request))
        .collect();
    let mut keep = keep.into_iter();
    app.mask_analysis
        .queue
        .retain(|_| keep.next().unwrap_or(false));
    if app.mask_analysis.queue.is_empty() {
        return;
    }
    let Some(model) = app.settings.background_removal_model.clone() else {
        app.mask_analysis.queue.clear();
        app.mask_analysis.failure = Some(Failure::NoModel);
        return;
    };
    let repaint = {
        let ctx = ctx.clone();
        Arc::new(move || ctx.request_repaint()) as Arc<dyn Fn() + Send + Sync>
    };
    let cache = app.media.proxy_cache();
    app.mask_analysis.start(cache, model, repaint);
}

/// Queues the span of every clip of the document that removes its background
/// (inside groups too), when a model is set up and the media cache is on. Spans that
/// failed or were cancelled wait for [`retry`].
fn ensure(app: &mut EditorApp) {
    if app.settings.background_removal_model.is_none()
        || app.media.proxy_cache().proxy_epoch().is_none()
    {
        return;
    }
    let project = app.root_project();
    let requests: Vec<Request> = project
        .timeline
        .clips_recursive()
        .into_iter()
        .filter(|clip| clip.effects.background_removal.is_some())
        .filter_map(|clip| request_of(app, project, clip))
        .collect();
    let analysis = &mut app.mask_analysis;
    // A model set up since then lifts the refusal of the earlier attempts.
    analysis
        .failed
        .retain(|(_, failure)| *failure != Failure::NoModel);
    for request in requests {
        if analysis.failure_of(&request).is_none() {
            analysis.enqueue(request);
        }
    }
}

/// What the person sees about the mask of one clip.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ClipMask {
    /// No model is set up.
    NoModel,
    /// The media cache is off.
    NoCache,
    /// Not a moving picture of a ready media item (yet).
    Unavailable,
    Waiting,
    /// Being computed; how far.
    Running(f32),
    Ready,
    Failed(Failure),
}

/// The mask status of clip `id` of the focused timeline.
pub(crate) fn clip_status(app: &EditorApp, id: ClipId) -> ClipMask {
    if app.settings.background_removal_model.is_none() {
        return ClipMask::NoModel;
    }
    if app.media.proxy_cache().proxy_epoch().is_none() {
        return ClipMask::NoCache;
    }
    match request_for(app, id) {
        Some(request) => app.mask_analysis.status_of(&request),
        None => ClipMask::Unavailable,
    }
}

/// Asks again for the mask of clip `id` after it failed or was cancelled.
pub(crate) fn retry(app: &mut EditorApp, id: ClipId) -> bool {
    let Some(request) = request_for(app, id) else {
        return false;
    };
    let analysis = &mut app.mask_analysis;
    analysis
        .failed
        .retain(|(known, _)| !known.same_target(&request));
    analysis.enqueue(request)
}

#[cfg(test)]
impl Analysis {
    /// Replaces the model check and the segmenter (tests use a stand-in model).
    pub(crate) fn use_backend(&mut self, factory: Factory, pin: Pin) {
        self.factory = factory;
        self.pin = pin;
    }

    /// Whether the running job's worker has finished (its result not yet collected).
    pub(crate) fn job_finished(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|job| job.handle.is_finished())
    }
}
