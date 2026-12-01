//! The mailbox contains only model snapshots, demand, and bounded audio pages.

use std::sync::{Mutex, MutexGuard, atomic::AtomicBool};

use super::{pages::View, *};

pub(super) struct Generation {
    pub cancelled: AtomicBool,
    pub config: AnalysisConfig,
    pub source: AnalysisSource,
}

impl Generation {
    pub fn with_source(source: AnalysisSource, config: AnalysisConfig) -> Self {
        Self {
            cancelled: AtomicBool::new(false),
            config,
            source,
        }
    }
    pub fn validate(&self, count: u64) -> Result<usize, WorkerError> {
        if count > self.config.max_buckets as u64 {
            Err(LevelError::CacheLimit {
                requested: count,
                limit: self.config.max_buckets,
            }
            .into())
        } else {
            Ok(count as usize)
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Demand {
    pub visible: usize,
    pub horizon: usize,
    pub prefetch: usize,
}

impl Demand {
    pub fn new(visible: usize, prefetch: usize, limit: usize) -> Self {
        Self {
            visible,
            horizon: visible.saturating_add(prefetch).min(limit),
            prefetch,
        }
    }
}

pub(super) struct State {
    pub generation: Arc<Generation>,
    pub pending: Option<Arc<Project>>,
    pub demand: Option<Demand>,
    pub view: Option<View>,
    pub retired: Option<View>,
    pub failure: Option<WorkerError>,
}

pub(super) struct Shared {
    pub state: Mutex<State>,
    pub stopped: AtomicBool,
    pub ended: AtomicBool,
    wake: crossbeam_channel::Sender<()>,
}

impl Shared {
    pub fn with_source(
        project: Arc<Project>,
        source: AnalysisSource,
        config: AnalysisConfig,
        wake: crossbeam_channel::Sender<()>,
    ) -> Self {
        Self {
            state: Mutex::new(State {
                generation: Arc::new(Generation::with_source(source, config)),
                pending: Some(project),
                demand: None,
                view: None,
                retired: None,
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

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        self.wake();
    }

    pub fn interrupted(&self, generation: &Generation) -> bool {
        self.stopped.load(Ordering::Acquire) || generation.cancelled.load(Ordering::Acquire)
    }
}
