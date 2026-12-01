//! Explicit preview proxy work, plus opt-in automatic work that always yields to
//! it (see `automatic`). UI owns stamps and handles, never native work.
use crate::media_cache::{MediaCache, RefreshTicket};
use crate::media_library::MediaLibrary;
use ct_engine::preview_sources::{PreviewProxy, PreviewSources};
use ct_model::{MediaId, MediaInfo, Time};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

pub use crate::media_cache::proxy::Failure;
pub use ct_media::proxy::Profile;
mod automatic;
mod batch;
pub use automatic::{
    EXPENSIVE_CODECS, FULL_HD_PIXELS, HIGH_FRAME_RATE, MAX_AUTOMATIC_ENTRIES, is_heavy_video,
};
pub use batch::{BatchPhase, BatchReport, BatchRow, MAX_BATCH_ENTRIES};
type Repaint = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone)]
pub struct Request {
    pub document: u64,
    pub media: MediaId,
    pub generation: u64,
    pub path: PathBuf,
    pub info: MediaInfo,
    pub refresh: Option<RefreshTicket>,
}

impl Request {
    /// A captured queue/picker target also retains its explicit-refresh authority.
    /// Existing ready associations keep the original identity-only predicate below.
    pub(crate) fn is_current(
        &self,
        document: u64,
        library: &MediaLibrary,
        project: &ct_model::Project,
    ) -> bool {
        self.current(document, library, project)
            && self.refresh.as_ref().is_none_or(RefreshTicket::is_current)
    }

    fn current(&self, document: u64, library: &MediaLibrary, project: &ct_model::Project) -> bool {
        self.document == document
            && project.media.iter().any(|item| {
                item.id == self.media && item.path == self.path && item.info == self.info
            })
            && library.get(self.media).is_some_and(|entry| {
                entry.generation() == self.generation
                    && entry.path == self.path
                    && entry.info.as_ref() == Some(&self.info)
            })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Idle,
    Running {
        stream: usize,
        frames: usize,
        source_time: Time,
    },
    Cancelling,
    Removing,
    Ready {
        streams: usize,
        unsupported: usize,
    },
    Cancelled,
    Failed(Failure),
}

struct Entry {
    request: Request,
    epoch: u64,
    cache: MediaCache,
    status: Status,
    ready: Vec<StreamProxy>,
    rejected: Vec<RejectedProxy>,
    profile: Profile,
    enabled: bool,
}

#[derive(Clone)]
struct StreamProxy {
    stream: usize,
    source: PreviewProxy,
    path: PathBuf,
}

#[derive(Clone)]
struct RejectedProxy {
    stream: usize,
    profile: Profile,
    path: PathBuf,
}

enum Outcome {
    Generated(Vec<StreamProxy>, usize, Profile),
    Removed,
    Pruned(bool),
}
enum Kind {
    Generate(Profile),
    Remove,
    Prune,
}
struct Job {
    request: Option<Request>,
    epoch: u64,
    removing: bool,
    cache: MediaCache,
    cancel: Arc<AtomicBool>,
    progress: Arc<Mutex<(usize, usize, Time)>>,
    result: crossbeam_channel::Receiver<Result<Outcome, Failure>>,
    thread: JoinHandle<()>,
    repaint: Repaint,
    batch_row: Option<usize>,
    stale: bool,
    /// Set only for opt-in automatic work, which yields to explicit work.
    automatic: Option<automatic::Running>,
}

/// Explicit Generate or Remove accepted while a preempted automatic job still
/// retires. Poll launches it on the single native slot as soon as that is free.
struct Deferred {
    cache: MediaCache,
    request: Request,
    kind: Kind,
    repaint: Repaint,
    epoch: u64,
}

#[derive(Default)]
pub struct Manager {
    entries: HashMap<MediaId, Entry>,
    job: Option<Job>,
    cleanup: Option<(MediaCache, Instant, Repaint)>,
    batch: Option<batch::Batch>,
    /// Explicit work waiting for a preempted automatic job to retire.
    pending: Option<Deferred>,
    /// Opt-in import candidates; they wait behind explicit work and batches.
    automatic: Vec<automatic::Candidate>,
    #[cfg(test)]
    before_work: Option<Repaint>,
}

impl Manager {
    /// UI schedules a bounded delayed repaint while cleanup or work is pending.
    pub fn needs_maintenance(&self) -> bool {
        self.busy() || self.cleanup.is_some() || !self.automatic.is_empty()
    }

    /// Any native, deferred or batch work, automatic work included.
    pub fn busy(&self) -> bool {
        self.job.is_some() || self.pending.is_some() || self.batch_active()
    }

    /// Whether explicit Generate, Remove and batch admission are refused. Only
    /// explicit work (including maintenance) refuses them: a running automatic
    /// job yields to the new explicit work instead (see `preempt_automatic`).
    pub fn explicit_busy(&self) -> bool {
        self.job.as_ref().is_some_and(|job| job.automatic.is_none())
            || self.pending.is_some()
            || self.batch_active()
    }

    /// Runs `hook` on every worker thread before its native or cache work (tests
    /// outside this module count and hold jobs through the same seam).
    #[cfg(test)]
    pub(crate) fn set_before_work(&mut self, hook: Option<Repaint>) {
        self.before_work = hook;
    }

    pub fn enabled(&self, media: MediaId) -> bool {
        self.entries.get(&media).is_some_and(|entry| entry.enabled)
    }
    pub fn profile(&self, media: MediaId) -> Option<Profile> {
        self.entries
            .get(&media)
            .filter(|entry| !entry.ready.is_empty())
            .map(|entry| entry.profile)
    }

    pub fn ready_streams(&self, media: MediaId) -> usize {
        self.entries
            .get(&media)
            .map_or(0, |entry| entry.ready.len())
    }

    pub fn status(&self, media: MediaId) -> Status {
        // Accepted explicit work reads like a job that has just started.
        if let Some(pending) = &self.pending
            && pending.request.media == media
        {
            return match pending.kind {
                Kind::Remove => Status::Removing,
                _ => Status::Running {
                    stream: 0,
                    frames: 0,
                    source_time: Time::ZERO,
                },
            };
        }
        // A preempted automatic job records nothing; its source waits again.
        if let Some(job) = &self.job
            && !job
                .automatic
                .as_ref()
                .is_some_and(automatic::Running::preempted)
            && job
                .request
                .as_ref()
                .is_some_and(|request| request.media == media)
        {
            if job.cancel.load(Ordering::Acquire) {
                return Status::Cancelling;
            }
            if job.removing {
                return Status::Removing;
            }
            let (stream, frames, source_time) =
                job.progress
                    .try_lock()
                    .map(|p| *p)
                    .unwrap_or((0, 0, Time::ZERO));
            return Status::Running {
                stream,
                frames,
                source_time,
            };
        }
        self.entries
            .get(&media)
            .map_or(Status::Idle, |entry| entry.status.clone())
    }

    pub fn start(
        &mut self,
        cache: MediaCache,
        request: Request,
        repaint: Repaint,
    ) -> Result<(), Failure> {
        self.start_with_profile(cache, request, Profile::default(), repaint)
    }

    pub fn start_with_profile(
        &mut self,
        cache: MediaCache,
        request: Request,
        profile: Profile,
        repaint: Repaint,
    ) -> Result<(), Failure> {
        if self.explicit_busy() {
            return Err(Failure::Busy);
        }
        if request.info.is_still_image || request.info.video.is_empty() {
            return Err(Failure::Generation("no eligible video stream".into()));
        }
        self.admit_explicit(cache, request, Kind::Generate(profile), repaint)
    }

    pub fn remove(
        &mut self,
        cache: MediaCache,
        request: Request,
        repaint: Repaint,
    ) -> Result<(), Failure> {
        if self.explicit_busy() {
            return Err(Failure::Busy);
        }
        self.admit_explicit(cache, request.clone(), Kind::Remove, repaint)?;
        for entry in self.entries.values_mut().filter(|entry| {
            entry.request.path == request.path && entry.request.info == request.info
        }) {
            entry.ready.clear();
            entry.enabled = false;
            entry.status = Status::Idle;
        }
        Ok(())
    }

    /// Explicit work starts at once on a free native slot. A running automatic
    /// job is preempted instead and the work is deferred until that worker has
    /// retired; poll then launches it before any batch row or candidate.
    fn admit_explicit(
        &mut self,
        cache: MediaCache,
        request: Request,
        kind: Kind,
        repaint: Repaint,
    ) -> Result<(), Failure> {
        if self.job.is_none() {
            return self.launch(cache, Some(request), kind, repaint);
        }
        // `explicit_busy` refused every other owner: only automatic work is left.
        let epoch = cache.proxy_epoch().ok_or(Failure::Disabled)?;
        self.preempt_automatic();
        self.pending = Some(Deferred {
            cache,
            request,
            kind,
            repaint,
            epoch,
        });
        Ok(())
    }

    /// Stops the running job, deferred explicit work and any explicit batch.
    /// Cancelling a running automatic job also discards the waiting automatic
    /// candidates, so no new automatic job replaces the cancelled one. Cancelling
    /// explicit work keeps them: they continue once the explicit work retired.
    pub fn cancel(&mut self) {
        let automatic = self.pending.is_none()
            && !self.batch_active()
            && self.job.as_ref().is_some_and(|job| {
                job.automatic
                    .as_ref()
                    .is_some_and(|running| !running.preempted())
            });
        if automatic {
            self.automatic.clear();
        }
        if let Some(Deferred {
            cache,
            request,
            repaint,
            epoch,
            ..
        }) = self.pending.take()
        {
            // The same outcome as explicit work cancelled before its work began.
            self.entry_mut(&request, epoch, &cache).status = Status::Cancelled;
            repaint();
        }
        if let Some(batch) = &mut self.batch
            && batch.active()
        {
            batch.stop(Failure::Cancelled);
            (batch.repaint)();
        }
        if let Some(job) = &self.job {
            job.cancel.store(true, Ordering::Release);
        }
    }

    /// Launches deferred explicit work once the preempted automatic job retired.
    /// Poll already expired it if its document, member or cache owner changed.
    fn dispatch_pending(&mut self) {
        if self.job.is_some() {
            return;
        }
        let Some(Deferred {
            cache,
            request,
            kind,
            repaint,
            epoch,
        }) = self.pending.take()
        else {
            return;
        };
        if let Err(error) = self.launch_with_epoch(
            cache.clone(),
            Some(request.clone()),
            kind,
            repaint.clone(),
            Some(epoch),
        ) {
            // Admission could not report this synchronously; the panel shows it.
            self.entry_mut(&request, epoch, &cache).status = Status::Failed(error);
            repaint();
        }
    }

    /// The runtime association of one project member, created on first use.
    fn entry_mut(&mut self, request: &Request, epoch: u64, cache: &MediaCache) -> &mut Entry {
        self.entries.entry(request.media).or_insert_with(|| Entry {
            request: request.clone(),
            epoch,
            cache: cache.clone(),
            status: Status::Idle,
            ready: Vec::new(),
            rejected: Vec::new(),
            profile: Profile::default(),
            enabled: false,
        })
    }

    pub fn set_enabled(&mut self, media: MediaId, enabled: bool) -> bool {
        let Some(entry) = self.entries.get(&media) else {
            return false;
        };
        if enabled && entry.ready.is_empty() {
            return false;
        }
        let identity = (entry.request.path.clone(), entry.request.info.clone());
        let mut changed = false;
        for entry in self
            .entries
            .values_mut()
            .filter(|entry| entry.request.path == identity.0 && entry.request.info == identity.1)
        {
            changed |= entry.enabled != enabled;
            entry.enabled = enabled && !entry.ready.is_empty();
        }
        changed
    }

    /// Keep the failed bundle out of playback even after both players switch
    /// to the original. Only an exact descriptor may revoke a ready stream.
    pub(crate) fn reject(&mut self, source: &PreviewProxy, detail: &str) -> bool {
        let mut changed = false;
        for entry in self.entries.values_mut() {
            let Some(at) = entry.ready.iter().position(|ready| &ready.source == source) else {
                continue;
            };
            let StreamProxy { stream, path, .. } = entry.ready.remove(at);
            entry
                .rejected
                .retain(|rejected| rejected.stream != stream || rejected.profile != entry.profile);
            entry.rejected.push(RejectedProxy {
                stream,
                profile: entry.profile,
                path,
            });
            entry.enabled = false;
            entry.status = Status::Failed(Failure::Generation(detail.to_owned()));
            changed = true;
        }
        changed
    }

    fn rejected_for<'a>(
        &'a self,
        request: &'a Request,
        cache: &'a MediaCache,
        epoch: u64,
        profile: Profile,
    ) -> impl Iterator<Item = &'a RejectedProxy> {
        self.entries
            .values()
            .filter(move |entry| {
                entry.request.document == request.document
                    && entry.request.path == request.path
                    && entry.request.info == request.info
                    && entry.epoch == epoch
                    && cache.same_owner(&entry.cache)
            })
            .flat_map(|entry| &entry.rejected)
            .filter(move |rejected| rejected.profile == profile)
    }

    pub fn sources(&self) -> PreviewSources {
        // Duplicated imports can share one source. The descriptor from one ready
        // entry is sufficient; duplicate identities are not passed to the engine.
        let mut seen = Vec::new();
        let mut ready = Vec::new();
        let mut entries: Vec<_> = self
            .entries
            .values()
            .filter(|entry| entry.enabled)
            .collect();
        entries.sort_by_key(|entry| entry.request.media);
        for entry in entries {
            for proxy in &entry.ready {
                let identity = (&entry.request.path, &entry.request.info, proxy.stream);
                if !seen.contains(&identity) {
                    seen.push(identity);
                    ready.push(proxy.source.clone());
                }
            }
        }
        PreviewSources::new(ready).unwrap_or_default()
    }

    pub fn proxy(&self, media: MediaId, stream: usize) -> Option<PreviewProxy> {
        let entry = self.entries.get(&media).filter(|entry| entry.enabled)?;
        entry
            .ready
            .iter()
            .find(|proxy| proxy.stream == stream)
            .map(|proxy| proxy.source.clone())
    }

    /// Called each UI frame, before either playback owner requests pictures.
    pub fn poll(&mut self, document: u64, library: &MediaLibrary, project: &ct_model::Project) {
        let cache = library.proxy_cache();
        let epoch = cache.proxy_epoch();
        self.entries.retain(|_, entry| {
            entry.request.current(document, library, project)
                && epoch == Some(entry.epoch)
                && cache.same_owner(&entry.cache)
        });
        // Pending targets must expire even while a native owner is still retiring.
        self.validate_batch(document, library, project, &cache, epoch);
        self.validate_automatic(document, library, project, &cache, epoch);
        if self.pending.as_ref().is_some_and(|pending| {
            epoch != Some(pending.epoch)
                || !cache.same_owner(&pending.cache)
                || !pending.request.current(document, library, project)
        }) {
            // Like an explicit job whose owner went stale: nothing is recorded.
            let pending = self.pending.take().unwrap();
            (pending.repaint)();
        }
        if let Some(job) = &mut self.job {
            if epoch != Some(job.epoch)
                || !cache.same_owner(&job.cache)
                || job.request.as_ref().is_some_and(|request| {
                    if job.batch_row.is_some() {
                        !request.is_current(document, library, project)
                    } else {
                        !request.current(document, library, project)
                    }
                })
            {
                job.stale = true;
                job.cancel.store(true, Ordering::Release);
            }
            if !job.thread.is_finished() {
                return;
            }
        }
        if let Some(job) = self.job.take() {
            let joined = job.thread.join().is_ok();
            let mut result = if joined {
                job.result.try_recv().unwrap_or(Err(Failure::WorkerFailed))
            } else {
                Err(Failure::WorkerFailed)
            };
            let valid = epoch == Some(job.epoch)
                && cache.same_owner(&job.cache)
                && (job.batch_row.is_none() || !job.stale)
                && job.request.as_ref().is_none_or(|request| {
                    if job.batch_row.is_some() {
                        request.is_current(document, library, project)
                    } else {
                        request.current(document, library, project)
                    }
                });
            // A worker can finish a cache hit after the active player has
            // rejected that same bundle. Do not adopt the hit or clear the
            // rejection just because the worker constructed a fresh descriptor.
            if valid
                && let Some(request) = &job.request
                && let Ok(Outcome::Generated(ready, _, profile)) = &result
                && self
                    .rejected_for(request, &cache, job.epoch, *profile)
                    .any(|rejected| {
                        ready.iter().any(|proxy| {
                            proxy.stream == rejected.stream && proxy.path == rejected.path
                        })
                    })
            {
                result = Err(Failure::Generation(
                    "preview proxy was rejected by playback".into(),
                ));
            }
            // Preemption is no user decision: a preempted job that still finished
            // is adopted, and one that stopped records nothing and waits again.
            let preempted = job
                .automatic
                .as_ref()
                .is_some_and(automatic::Running::preempted);
            let cancelled = job.cancel.load(Ordering::Acquire) && !preempted;
            if let Some(row) = job.batch_row
                && let Some(batch) = &mut self.batch
            {
                batch.completed(row, valid, cancelled, &result);
            }
            // The cache reports a cancel between its stages as Stale; with the
            // request, epoch and owner still current only the preemption caused it.
            if preempted && matches!(result, Err(Failure::Cancelled | Failure::Stale)) {
                if valid && let Some(running) = job.automatic {
                    self.automatic.insert(0, running.into_candidate());
                }
            } else if valid && let Some(request) = job.request {
                let entry = self.entry_mut(&request, job.epoch, &job.cache);
                if cancelled {
                    entry.status = Status::Cancelled;
                } else {
                    match result {
                        Ok(Outcome::Generated(ready, unsupported, profile)) => {
                            entry.profile = profile;
                            entry.status = Status::Ready {
                                streams: ready.len(),
                                unsupported,
                            };
                            entry.enabled = !ready.is_empty();
                            // Exact-path aliases name one original representation. A
                            // new explicit generation replaces its descriptor identity
                            // everywhere, including the engine's fallback quarantine.
                            for alias in self.entries.values_mut().filter(|alias| {
                                alias.request.path == request.path
                                    && alias.request.info == request.info
                            }) {
                                alias.rejected.retain(|rejected| {
                                    rejected.profile != profile
                                        || !ready
                                            .iter()
                                            .any(|proxy| proxy.stream == rejected.stream)
                                });
                                alias.ready = ready.clone();
                                alias.profile = profile;
                                alias.enabled = !ready.is_empty();
                                alias.status = Status::Ready {
                                    streams: ready.len(),
                                    unsupported,
                                };
                            }
                        }
                        Ok(Outcome::Removed) => {
                            entry.status = Status::Idle;
                            for alias in self.entries.values_mut().filter(|alias| {
                                alias.request.path == request.path
                                    && alias.request.info == request.info
                            }) {
                                alias.rejected.clear();
                            }
                            self.cleanup = Some((job.cache, Instant::now(), job.repaint));
                        }
                        Err(failure) => entry.status = Status::Failed(failure),
                        Ok(Outcome::Pruned(_)) => unreachable!(),
                    }
                }
            } else if valid {
                let pending = matches!(result, Ok(Outcome::Pruned(true)) | Err(Failure::Busy));
                self.cleanup = pending.then(|| {
                    (
                        job.cache,
                        Instant::now() + Duration::from_secs(1),
                        job.repaint,
                    )
                });
            }
        }
        self.adopt_aliases(document, library, project);
        self.dispatch_pending();
        self.dispatch_batch(document, library, project);
        if self.job.is_none()
            && !self.batch_active()
            && self
                .cleanup
                .as_ref()
                .is_some_and(|(_, due, _)| *due <= Instant::now())
        {
            let (cache, _, repaint) = self.cleanup.take().unwrap();
            if let Err(Failure::Busy) =
                self.launch(cache.clone(), None, Kind::Prune, repaint.clone())
            {
                self.cleanup = Some((cache, Instant::now() + Duration::from_secs(1), repaint));
            }
        }
    }

    fn adopt_aliases(
        &mut self,
        document: u64,
        library: &MediaLibrary,
        project: &ct_model::Project,
    ) {
        for item in &project.media {
            if self.entries.contains_key(&item.id) {
                continue;
            }
            let Some(existing) = self.entries.values().find(|entry| {
                (!entry.ready.is_empty() || !entry.rejected.is_empty())
                    && entry.request.path == item.path
                    && entry.request.info == item.info
            }) else {
                continue;
            };
            let Some(request) = library.proxy_request(document, item.id) else {
                continue;
            };
            let entry = Entry {
                request,
                epoch: existing.epoch,
                cache: existing.cache.clone(),
                status: existing.status.clone(),
                ready: existing.ready.clone(),
                rejected: existing.rejected.clone(),
                profile: existing.profile,
                enabled: existing.enabled,
            };
            self.entries.insert(item.id, entry);
        }
    }

    fn launch(
        &mut self,
        cache: MediaCache,
        request: Option<Request>,
        kind: Kind,
        repaint: Repaint,
    ) -> Result<(), Failure> {
        self.launch_with_epoch(cache, request, kind, repaint, None)
    }

    fn launch_with_epoch(
        &mut self,
        cache: MediaCache,
        request: Option<Request>,
        kind: Kind,
        repaint: Repaint,
        expected_epoch: Option<u64>,
    ) -> Result<(), Failure> {
        // Public admission includes pending batch work; this guard is only the
        // native slot, or the queue would refuse to dispatch its own next item.
        if self.job.is_some() {
            return Err(Failure::Busy);
        }
        let epoch = cache.proxy_epoch().ok_or(Failure::Disabled)?;
        if expected_epoch.is_some_and(|expected| expected != epoch) {
            return Err(Failure::Stale);
        }
        let removing = matches!(kind, Kind::Remove);
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(Mutex::new((0, 0, Time::ZERO)));
        let (tx, result) = crossbeam_channel::bounded(1);
        let rejected = match (&kind, &request) {
            (Kind::Generate(profile), Some(request)) => self
                .rejected_for(request, &cache, epoch, *profile)
                .map(|rejected| (rejected.stream, rejected.path.clone()))
                .collect(),
            _ => HashMap::new(),
        };
        let owned_cache = cache.clone();
        let owned_request = request.clone();
        let stop = cancel.clone();
        let latest = progress.clone();
        let wake = repaint.clone();
        #[cfg(test)]
        let before_work = self.before_work.clone();
        let thread = std::thread::Builder::new()
            .name("preview-proxy".into())
            .spawn(move || {
                #[cfg(test)]
                if let Some(hook) = before_work {
                    hook();
                }
                let cancelled =
                    || stop.load(Ordering::Acquire) || owned_cache.proxy_epoch() != Some(epoch);
                let value = if cancelled() {
                    Err(Failure::Cancelled)
                } else {
                    match kind {
                        Kind::Generate(profile) => generate(
                            &owned_cache,
                            epoch,
                            owned_request.as_ref().unwrap(),
                            profile,
                            &rejected,
                            &cancelled,
                            &latest,
                            &wake,
                        ),
                        Kind::Remove => {
                            let r = owned_request.as_ref().unwrap();
                            owned_cache
                                .remove_proxy_videos(
                                    &r.path,
                                    &r.info,
                                    r.refresh.as_ref(),
                                    &cancelled,
                                )
                                .map(|()| Outcome::Removed)
                        }
                        Kind::Prune => owned_cache.prune_proxies().map(Outcome::Pruned),
                    }
                };
                let _ = tx.send(value);
                wake();
            })
            .map_err(|error| Failure::Storage(error.to_string()))?;
        self.job = Some(Job {
            request,
            epoch,
            removing,
            cache,
            cancel,
            progress,
            result,
            thread,
            repaint,
            batch_row: None,
            stale: false,
            automatic: None,
        });
        Ok(())
    }
}

impl Drop for Manager {
    fn drop(&mut self) {
        // Only application teardown may detach a retiring worker. It owns its
        // staging cleanup; native calls are never joined on the UI shutdown path.
        self.cancel();
    }
}

#[allow(clippy::too_many_arguments)]
fn generate(
    cache: &MediaCache,
    epoch: u64,
    request: &Request,
    profile: Profile,
    rejected: &HashMap<usize, PathBuf>,
    cancel: &dyn Fn() -> bool,
    progress: &Mutex<(usize, usize, Time)>,
    repaint: &Repaint,
) -> Result<Outcome, Failure> {
    let mut ready = Vec::new();
    let mut unsupported = 0;
    for stream in &request.info.video {
        if cancel() {
            return Err(Failure::Cancelled);
        }
        let value = cache.proxy_video_replacing_rejected(
            &request.path,
            &request.info,
            stream.index,
            profile,
            request.refresh.as_ref(),
            rejected.get(&stream.index).map(PathBuf::as_path),
            cancel,
            |p| {
                *progress.lock().unwrap_or_else(|error| error.into_inner()) =
                    (stream.index, p.frames, p.source_time);
                repaint();
            },
        );
        match value {
            Ok(value) => ready.push(StreamProxy {
                stream: stream.index,
                source: PreviewProxy::new(
                    request.path.clone(),
                    request.info.clone(),
                    stream.index,
                    value.path.clone(),
                    value.index,
                    value.lease,
                )
                .map_err(|error| Failure::Generation(error.to_string()))?,
                path: value.path,
            }),
            Err(Failure::Generation(_)) => unsupported += 1,
            Err(error) => return Err(error),
        }
        if cache.proxy_epoch() != Some(epoch) {
            return Err(Failure::Stale);
        }
    }
    if ready.is_empty() {
        return Err(Failure::Generation("no supported stream completed".into()));
    }
    Ok(Outcome::Generated(ready, unsupported, profile))
}

#[cfg(test)]
mod tests;
