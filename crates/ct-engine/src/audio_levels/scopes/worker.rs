//! One asynchronous native owner for an admitted manifest's source histories.

use std::sync::{Arc, atomic::Ordering};
use std::thread::JoinHandle;

use super::{ExecutionError, ResolvedSource, ScopeManifest, ScopedEvaluator, SourceKey};
use crate::audio_levels::worker::{Evaluation, Repaint, WorkerError};
use crate::audio_levels::{EnvelopeWindow, SpectrumSnapshot, StereoPeak};

mod lookup;
mod registry;
mod run;
mod shared;
use super::execution::LocalContext;
use shared::{Demand, Generation, Shared};

type Factory = dyn FnMut(
        Arc<ScopeManifest>,
        SourceKey,
        &LocalContext,
    ) -> Result<Box<dyn Evaluation>, ExecutionError>
    + Send;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ScopedWorkerError {
    #[error("audio request belongs to a different manifest")]
    MismatchedRequest,
    #[error(transparent)]
    Execution(#[from] ExecutionError),
    #[error(transparent)]
    Worker(#[from] WorkerError),
}

#[derive(Debug, Clone, PartialEq)]
pub enum ScopedLookup<T> {
    Ready(T),
    Pending,
    Failed(ScopedWorkerError),
}

/// One lazy evaluator per admitted key, with shared immutable local contexts.
/// Retained evaluator and mirror payloads each obey the manifest capacity. One
/// publication adds at most 163 typed buckets plus one retired 64-bucket tail.
/// Allocators, project contexts, FFT scratch and native decoders are not RSS-capped.
/// All native construction, evaluation and destruction happen on one actor thread.
pub struct ScopedWorker {
    shared: Arc<Shared>,
    thread: JoinHandle<()>,
}

impl ScopedWorker {
    pub fn spawn(
        manifest: Arc<ScopeManifest>,
        repaint: Repaint,
    ) -> Result<Self, ScopedWorkerError> {
        Self::start_using(manifest, repaint, |manifest, key, context| {
            Ok(Box::new(ScopedEvaluator::with_context(
                manifest, key, context,
            )?))
        })
    }

    fn start_using(
        manifest: Arc<ScopeManifest>,
        repaint: Repaint,
        factory: impl FnMut(
            Arc<ScopeManifest>,
            SourceKey,
            &LocalContext,
        ) -> Result<Box<dyn Evaluation>, ExecutionError>
        + Send
        + 'static,
    ) -> Result<Self, ScopedWorkerError> {
        let (wake, receiver) = crossbeam_channel::bounded(1);
        let shared = Arc::new(Shared::new(manifest, wake));
        let work = shared.clone();
        let thread = std::thread::Builder::new()
            .name("scoped-audio-levels".into())
            .spawn(move || run::worker(work, receiver, repaint, Box::new(factory)))
            .map_err(|error| WorkerError::Spawn(error.to_string()))?;
        Ok(Self { shared, thread })
    }

    /// Atomically replace the complete frame demand, coalescing duplicate keys.
    /// Even an empty batch must name the current immutable manifest. Invalid
    /// batches leave prior demand and history intact. No request is retained.
    pub fn request_frame(
        &self,
        owner: &Arc<ScopeManifest>,
        requests: &[ResolvedSource<'_>],
        prefetch_buckets: usize,
    ) -> Result<(), ScopedWorkerError> {
        let mut proposed = [None; super::MAX_SOURCES];
        {
            let mut state = self.shared.lock();
            self.shared.ensure_running()?;
            if !Arc::ptr_eq(owner, &state.generation.manifest) {
                return Err(ScopedWorkerError::MismatchedRequest);
            }
            for request in requests {
                let index = state.generation.index(request)?;
                let visible = request.completed_buckets as usize;
                let limit = request.source.config.max_buckets;
                let demand = Demand {
                    visible,
                    horizon: visible.saturating_add(prefetch_buckets).min(limit),
                };
                let slot: &mut Option<Demand> = &mut proposed[index];
                *slot = Some(slot.map_or(demand, |old| Demand {
                    visible: old.visible.max(demand.visible),
                    horizon: old.horizon.max(demand.horizon),
                }));
            }
            state.demand = proposed;
        }
        self.shared.wake();
        Ok(())
    }

    /// A fresh private generation also permits an explicit retry of the same
    /// manifest. Old native owners and populated mirrors retire on the actor.
    pub fn replace(&self, manifest: Arc<ScopeManifest>) -> Result<(), ScopedWorkerError> {
        let generation = Arc::new(Generation::new(manifest));
        let views = shared::empty_views();
        let previous = {
            let mut state = self.shared.lock();
            self.shared.ensure_running()?;
            state.generation.cancelled.store(true, Ordering::Release);
            let previous = std::mem::replace(&mut state.generation, generation);
            let old = std::mem::replace(&mut state.views, views);
            if old.iter().any(Option::is_some) {
                debug_assert!(state.retired.is_none());
                state.retired = Some(old);
            }
            state.demand = [None; super::MAX_SOURCES];
            state.failures.fill(None);
            state.failure = None;
            state.pending = true;
            previous
        };
        drop(previous);
        self.shared.wake();
        Ok(())
    }

    pub fn lookup(&self, request: &ResolvedSource<'_>) -> ScopedLookup<StereoPeak> {
        lookup::peak(&self.shared, request)
    }

    pub fn lookup_window(&self, request: &ResolvedSource<'_>) -> ScopedLookup<EnvelopeWindow> {
        lookup::window(&self.shared, request)
    }

    pub fn lookup_spectrum(&self, request: &ResolvedSource<'_>) -> ScopedLookup<SpectrumSnapshot> {
        lookup::spectrum(&self.shared, request)
    }

    pub fn stop(&self) {
        self.shared.stopped.store(true, Ordering::Release);
        self.shared.wake();
    }

    pub fn is_finished(&self) -> bool {
        self.thread.is_finished()
    }
}

impl Drop for ScopedWorker {
    fn drop(&mut self) {
        self.stop();
        // Detach: the actor owns every native resource and populated mirror.
    }
}

#[cfg(test)]
mod publication_tests;

#[cfg(test)]
mod ownership_tests;
