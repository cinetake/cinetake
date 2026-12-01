//! Asynchronous owner of one canonical level history at a time.
//!
//! A single worker survives explicit snapshot replacements. Time requests only
//! change its bounded lookahead demand; they never reset mixer history. Drop
//! signals cancellation without joining or destroying native audio resources.
//! The evaluator's stable-source, decoder-error and non-preemptible I/O limits
//! still apply. Callers must invalidate on audio/source, fps and composition
//! identity changes, not merely on a playback audio-change classification.

use std::sync::{Arc, atomic::Ordering};
use std::thread::JoinHandle;

use ct_model::{Project, Time};

#[cfg(test)]
use super::MAX_BUCKETS;
use super::{
    AnalysisConfig, AnalysisSource, BUCKET_FRAMES, EnvelopeWindow, FIRST_SPECTRUM_BUCKET,
    LevelError, LevelEvaluator, PayloadMode, SAMPLE_RATE, SpectrumBands, SpectrumBucket,
    SpectrumSnapshot, StereoEnvelope, StereoPeak, WINDOW_BUCKETS,
};

pub(super) mod pages;
mod run;
mod shared;
use shared::{Generation, Shared};

pub type Repaint = Arc<dyn Fn() + Send + Sync>;

#[derive(Debug, Clone, PartialEq)]
pub enum Lookup {
    Ready(StereoPeak),
    Pending,
    Failed(WorkerError),
}

#[derive(Debug, Clone, PartialEq)]
// The fixed 100-bucket value avoids allocation on UI lookup.
#[allow(clippy::large_enum_variant)]
pub enum EnvelopeLookup {
    Ready(EnvelopeWindow),
    Pending,
    Failed(WorkerError),
}

#[derive(Debug, Clone, PartialEq)]
// One bounded copy exposes both signals from one generation observation.
#[allow(clippy::large_enum_variant)]
pub enum SpectrumLookup {
    Ready(SpectrumSnapshot),
    Pending,
    Failed(WorkerError),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WorkerError {
    #[error(transparent)]
    Level(#[from] LevelError),
    #[error("could not start audio level worker: {0}")]
    Spawn(String),
    #[error("audio level worker failed; explicitly replace the snapshot to retry")]
    WorkerFailed,
    #[error("audio level worker was stopped")]
    Stopped,
}

/// Immutable typed pages mirror the evaluator's bounded cache. Payload can
/// occupy twice the configured budget, plus page metadata and bounded scratch;
/// this is not a total process-memory bound. No page escapes this owner.
pub struct LevelWorker {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl LevelWorker {
    pub fn spawn(
        project: Arc<Project>,
        max_buckets: usize,
        repaint: Repaint,
    ) -> Result<Self, WorkerError> {
        Self::spawn_with_config(
            project,
            AnalysisConfig {
                mode: PayloadMode::Peaks,
                max_buckets,
            },
            repaint,
        )
    }

    pub fn spawn_with_config(
        project: Arc<Project>,
        config: AnalysisConfig,
        repaint: Repaint,
    ) -> Result<Self, WorkerError> {
        Self::spawn_with_source(project, AnalysisSource::Composition, config, repaint)
    }

    /// One immutable source per generation; track buses are pre-master and omit clicks.
    /// Invalid source/configuration fails before a worker or native owner is created.
    pub fn spawn_with_source(
        project: Arc<Project>,
        source: AnalysisSource,
        config: AnalysisConfig,
        repaint: Repaint,
    ) -> Result<Self, WorkerError> {
        Self::start_with_source_using(
            project,
            source,
            config,
            repaint,
            |project, source, config| {
                Ok(
                    Box::new(LevelEvaluator::with_source(project, source, config)?)
                        as Box<dyn Evaluation>,
                )
            },
            |work| {
                std::thread::Builder::new()
                    .name("audio-levels".into())
                    .spawn(work)
            },
        )
    }

    /// A bad visible time clears obsolete demand without poisoning known peaks.
    /// Lookahead is clamped to the budget. A failed generation accepts demands
    /// but remains failed until an explicit replacement; it is never retried here.
    pub fn request(&self, at: Time, prefetch_buckets: usize) -> Result<(), WorkerError> {
        let result = {
            let mut state = self.shared.lock();
            self.ensure_running()?;
            let result = state.generation.validate(bucket_count(at));
            state.demand = result.as_ref().ok().map(|&visible| {
                shared::Demand::new(
                    visible,
                    prefetch_buckets,
                    state.generation.config.max_buckets,
                )
            });
            result
        };
        self.shared.wake();
        result.map(|_| ())
    }

    /// Preserve source, mode and budget at the replacement's publication.
    /// A preserved track must exist in the new root timeline.
    pub fn replace(&self, project: Arc<Project>) -> Result<(), WorkerError> {
        self.replace_config(project, None, None)
    }

    /// Invalid configuration never cancels or changes the current generation.
    /// A retained visible demand beyond the new budget is cleared, not clamped.
    pub fn replace_with_config(
        &self,
        project: Arc<Project>,
        config: AnalysisConfig,
    ) -> Result<(), WorkerError> {
        config.validate()?;
        self.replace_config(project, None, Some(config))
    }

    /// Source-only changes still replace history, even with the same project Arc.
    /// Invalid source/configuration leaves the current generation fully intact.
    pub fn replace_with_source(
        &self,
        project: Arc<Project>,
        source: AnalysisSource,
        config: AnalysisConfig,
    ) -> Result<(), WorkerError> {
        config.validate()?;
        source.validate(&project)?;
        self.replace_config(project, Some(source), Some(config))
    }

    fn replace_config(
        &self,
        project: Arc<Project>,
        source: Option<AnalysisSource>,
        config: Option<AnalysisConfig>,
    ) -> Result<(), WorkerError> {
        self.ensure_running()?;
        // Allocation precedes the lock. Resolve preserved source/config together
        // under the publication lock, before changing any visible state.
        let mut generation = Arc::new(Generation::with_source(
            source.unwrap_or_default(),
            config.unwrap_or_default(),
        ));
        let previous = {
            let mut state = self.shared.lock();
            self.ensure_running()?;
            let proposed = Arc::get_mut(&mut generation).expect("unpublished generation");
            proposed.source = source.unwrap_or(state.generation.source);
            proposed.config = config.unwrap_or(state.generation.config);
            proposed.source.validate(&project)?;
            let limit = generation.config.max_buckets;
            state.demand = state
                .demand
                .filter(|demand| demand.visible <= limit)
                .map(|demand| shared::Demand::new(demand.visible, demand.prefetch, limit));
            state.generation.cancelled.store(true, Ordering::Release);
            state.generation = generation;
            state.failure = None;
            if let Some(view) = state.view.take() {
                debug_assert!(state.retired.is_none());
                state.retired = Some(view);
            }
            state.pending.replace(project)
        };
        drop(previous);
        self.shared.wake();
        Ok(())
    }

    /// Exact current-time lookup, not the result of the previous UI-frame request.
    /// Contention returns Pending; no native work or allocation holds this lock.
    pub fn lookup(&self, at: Time) -> Lookup {
        if self.shared.stopped.load(Ordering::Acquire) {
            return Lookup::Failed(WorkerError::Stopped);
        }
        // Known zero is mode- and budget-independent, including contention.
        if bucket_count(at) == 0 {
            return Lookup::Ready(StereoPeak::default());
        }
        let state = match self.shared.state.try_lock() {
            Ok(state) => state,
            Err(std::sync::TryLockError::Poisoned(error)) => error.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return Lookup::Pending,
        };
        let count = match state.generation.validate(bucket_count(at)) {
            Ok(count) => count,
            Err(error) => return Lookup::Failed(error),
        };
        if count == 0 {
            return Lookup::Ready(StereoPeak::default());
        }
        if let Some(peak) = state.view.as_ref().and_then(|view| view.get(count - 1)) {
            return Lookup::Ready(peak);
        }
        if let Some(error) = &state.failure {
            return Lookup::Failed(error.clone());
        }
        if self.shared.ended.load(Ordering::Acquire) {
            return Lookup::Failed(WorkerError::WorkerFailed);
        }
        Lookup::Pending
    }

    /// One coherent signed history window from the current generation. The
    /// bounded stack buffer is initialized before one nonblocking mailbox lock.
    pub fn lookup_window(&self, at: Time) -> EnvelopeLookup {
        if self.shared.stopped.load(Ordering::Acquire) {
            return EnvelopeLookup::Failed(WorkerError::Stopped);
        }
        let mut window = [StereoEnvelope::default(); WINDOW_BUCKETS];
        let state = match self.shared.state.try_lock() {
            Ok(state) => state,
            Err(std::sync::TryLockError::Poisoned(error)) => error.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return EnvelopeLookup::Pending,
        };
        if !state.generation.config.mode.supports_waveform() {
            return EnvelopeLookup::Failed(LevelError::WaveformUnavailable.into());
        }
        let count = match state.generation.validate(bucket_count(at)) {
            Ok(count) => count,
            Err(error) => return EnvelopeLookup::Failed(error),
        };
        if count == 0
            || state
                .view
                .as_ref()
                .is_some_and(|view| view.window(count, &mut window))
        {
            return EnvelopeLookup::Ready(window);
        }
        if let Some(error) = &state.failure {
            return EnvelopeLookup::Failed(error.clone());
        }
        if self.shared.ended.load(Ordering::Acquire) {
            return EnvelopeLookup::Failed(WorkerError::WorkerFailed);
        }
        EnvelopeLookup::Pending
    }

    /// One generation-locked waveform and spectrum at the requested completed
    /// bucket. None bands are known startup, not a missing or silent FFT result.
    pub fn lookup_spectrum(&self, at: Time) -> SpectrumLookup {
        if self.shared.stopped.load(Ordering::Acquire) {
            return SpectrumLookup::Failed(WorkerError::Stopped);
        }
        let mut window = [StereoEnvelope::default(); WINDOW_BUCKETS];
        let state = match self.shared.state.try_lock() {
            Ok(state) => state,
            Err(std::sync::TryLockError::Poisoned(error)) => error.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return SpectrumLookup::Pending,
        };
        if state.generation.config.mode != PayloadMode::Spectrum {
            return SpectrumLookup::Failed(LevelError::SpectrumUnavailable.into());
        }
        let count = match state.generation.validate(bucket_count(at)) {
            Ok(count) => count,
            Err(error) => return SpectrumLookup::Failed(error),
        };
        if count == 0 {
            return SpectrumLookup::Ready(SpectrumSnapshot {
                window,
                bands: None,
            });
        }
        if let Some(view) = &state.view
            && view.window(count, &mut window)
            && let Some(bands) = view.spectrum(count - 1)
        {
            return SpectrumLookup::Ready(SpectrumSnapshot {
                window,
                bands: (count >= FIRST_SPECTRUM_BUCKET).then_some(bands),
            });
        }
        if let Some(error) = &state.failure {
            return SpectrumLookup::Failed(error.clone());
        }
        if self.shared.ended.load(Ordering::Acquire) {
            return SpectrumLookup::Failed(WorkerError::WorkerFailed);
        }
        SpectrumLookup::Pending
    }

    /// Best-effort progress for the current generation; contention reports zero.
    /// Use lookup for authoritative availability of a particular time.
    pub fn completed_buckets(&self) -> usize {
        match self.shared.state.try_lock() {
            Ok(state) => state.view.as_ref().map_or(0, |view| view.completed),
            Err(std::sync::TryLockError::Poisoned(error)) => error
                .into_inner()
                .view
                .as_ref()
                .map_or(0, |view| view.completed),
            Err(std::sync::TryLockError::WouldBlock) => 0,
        }
    }

    pub fn stop(&self) {
        self.shared.stop();
    }

    /// Observation only. UI callers never need to wait for this to become true.
    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().map_or_else(
            || self.shared.ended.load(Ordering::Acquire),
            JoinHandle::is_finished,
        )
    }

    fn ensure_running(&self) -> Result<(), WorkerError> {
        if self.shared.stopped.load(Ordering::Acquire) {
            Err(WorkerError::Stopped)
        } else if self.shared.ended.load(Ordering::Acquire) {
            Err(WorkerError::WorkerFailed)
        } else {
            Ok(())
        }
    }

    #[cfg(test)]
    fn start_using(
        project: Arc<Project>,
        max_buckets: usize,
        repaint: Repaint,
        factory: impl FnMut(Arc<Project>, usize) -> Result<Box<dyn Evaluation>, LevelError>
        + Send
        + 'static,
        launch: impl FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>>,
    ) -> Result<Self, WorkerError> {
        let mut factory = factory;
        Self::start_with_config_using(
            project,
            AnalysisConfig {
                mode: PayloadMode::Peaks,
                max_buckets,
            },
            repaint,
            move |project, config| factory(project, config.max_buckets),
            launch,
        )
    }

    #[cfg(test)]
    fn start_with_config_using(
        project: Arc<Project>,
        config: AnalysisConfig,
        repaint: Repaint,
        factory: impl FnMut(Arc<Project>, AnalysisConfig) -> Result<Box<dyn Evaluation>, LevelError>
        + Send
        + 'static,
        launch: impl FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>>,
    ) -> Result<Self, WorkerError> {
        let mut factory = factory;
        Self::start_with_source_using(
            project,
            AnalysisSource::Composition,
            config,
            repaint,
            move |project, _, config| factory(project, config),
            launch,
        )
    }

    fn start_with_source_using(
        project: Arc<Project>,
        source: AnalysisSource,
        config: AnalysisConfig,
        repaint: Repaint,
        factory: impl FnMut(
            Arc<Project>,
            AnalysisSource,
            AnalysisConfig,
        ) -> Result<Box<dyn Evaluation>, LevelError>
        + Send
        + 'static,
        launch: impl FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>>,
    ) -> Result<Self, WorkerError> {
        config.validate()?;
        source.validate(&project)?;
        let (wake, receiver) = crossbeam_channel::bounded(1);
        let shared = Arc::new(Shared::with_source(project, source, config, wake));
        let work = shared.clone();
        let thread = launch(Box::new(move || {
            run::worker(work, receiver, repaint, factory)
        }))
        .map_err(|error| WorkerError::Spawn(error.to_string()))?;
        Ok(Self {
            shared,
            thread: Some(thread),
        })
    }
}

impl Drop for LevelWorker {
    fn drop(&mut self) {
        self.stop();
        // Dropping JoinHandle detaches. The worker retains all native ownership.
    }
}

pub(super) trait Evaluation {
    fn evaluate(
        &mut self,
        at: Time,
        interrupted: &dyn Fn() -> bool,
    ) -> Result<StereoPeak, LevelError>;
    fn cached(&self, at: Time) -> Option<StereoPeak>;
    fn cached_envelope(&self, _at: Time) -> Option<StereoEnvelope> {
        None
    }
    fn cached_spectrum_bucket(&self, _at: Time) -> Option<SpectrumBucket> {
        None
    }
    fn completed_buckets(&self) -> usize;
}

impl Evaluation for LevelEvaluator {
    fn evaluate(
        &mut self,
        at: Time,
        interrupted: &dyn Fn() -> bool,
    ) -> Result<StereoPeak, LevelError> {
        self.evaluate(at, interrupted)
    }
    fn cached(&self, at: Time) -> Option<StereoPeak> {
        self.cached(at)
    }
    fn cached_envelope(&self, at: Time) -> Option<StereoEnvelope> {
        self.cached_envelope(at)
    }
    fn cached_spectrum_bucket(&self, at: Time) -> Option<SpectrumBucket> {
        self.cached_spectrum_bucket(at)
    }
    fn completed_buckets(&self) -> usize {
        self.completed_buckets()
    }
}

fn bucket_count(at: Time) -> u64 {
    at.to_samples(SAMPLE_RATE).max(0) as u64 / BUCKET_FRAMES as u64
}

fn time(count: usize) -> Time {
    // Every caller is bounded by MAX_BUCKETS before reaching this conversion.
    Time::from_samples((count * BUCKET_FRAMES) as i64, SAMPLE_RATE)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod concurrency_tests;

#[cfg(test)]
mod envelope_tests;

#[cfg(test)]
mod spectrum_tests;

#[cfg(test)]
mod source_tests;
