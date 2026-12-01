use std::sync::{Mutex, MutexGuard, atomic::AtomicBool};

use super::*;
use crate::audio_levels::worker::pages::View;

pub(super) struct Generation {
    pub manifest: Arc<ScopeManifest>,
    pub cancelled: AtomicBool,
}

impl Generation {
    pub fn new(manifest: Arc<ScopeManifest>) -> Self {
        Self {
            manifest,
            cancelled: AtomicBool::new(false),
        }
    }

    pub fn index(&self, request: &ResolvedSource<'_>) -> Result<usize, ScopedWorkerError> {
        if !std::ptr::eq(request.owner, self.manifest.as_ref()) {
            return Err(ScopedWorkerError::MismatchedRequest);
        }
        self.manifest
            .sources
            .binary_search_by(|source| source.key.cmp(&request.source.key))
            .map_err(|_| ScopedWorkerError::MismatchedRequest)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Demand {
    pub visible: usize,
    pub horizon: usize,
}

pub(super) type Views = [Option<View>; super::super::MAX_SOURCES];

pub(super) fn empty_views() -> Views {
    std::array::from_fn(|_| None)
}

pub(super) struct State {
    pub generation: Arc<Generation>,
    pub pending: bool,
    pub demand: [Option<Demand>; super::super::MAX_SOURCES],
    pub views: Views,
    pub retired: Option<Views>,
    pub failures: [Option<ScopedWorkerError>; super::super::MAX_SOURCES],
    pub failure: Option<ScopedWorkerError>,
}

pub(super) struct Shared {
    pub state: Mutex<State>,
    pub stopped: AtomicBool,
    pub ended: AtomicBool,
    wake: crossbeam_channel::Sender<()>,
}

impl Shared {
    pub fn new(manifest: Arc<ScopeManifest>, wake: crossbeam_channel::Sender<()>) -> Self {
        Self {
            state: Mutex::new(State {
                generation: Arc::new(Generation::new(manifest)),
                pending: true,
                demand: [None; super::super::MAX_SOURCES],
                views: empty_views(),
                retired: None,
                failures: std::array::from_fn(|_| None),
                failure: None,
            }),
            stopped: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            wake,
        }
    }
    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }
    pub fn wake(&self) {
        let _ = self.wake.try_send(());
    }
    pub fn ensure_running(&self) -> Result<(), ScopedWorkerError> {
        if self.stopped.load(Ordering::Acquire) {
            Err(WorkerError::Stopped.into())
        } else if self.ended.load(Ordering::Acquire) {
            Err(WorkerError::WorkerFailed.into())
        } else {
            Ok(())
        }
    }
    pub fn interrupted(&self, generation: &Generation) -> bool {
        self.stopped.load(Ordering::Acquire) || generation.cancelled.load(Ordering::Acquire)
    }
}
