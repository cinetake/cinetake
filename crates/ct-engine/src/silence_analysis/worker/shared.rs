//! Native ownership never enters the mailbox.

use std::sync::{Mutex, MutexGuard, atomic::AtomicBool};

use super::*;

pub(super) struct Generation {
    pub request: Request,
    pub cancelled: AtomicBool,
}

impl Generation {
    pub fn new(request: Request) -> Self {
        Self {
            request,
            cancelled: AtomicBool::new(false),
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    pub current: Option<Arc<Generation>>,
    pub pending: Option<Arc<Generation>>,
    pub result: Option<Result<Arc<Report>, Arc<WorkerError>>>,
    /// True only while the analyzer owns a taken request, including native unwind.
    pub active: bool,
}

impl State {
    pub fn is_current(&self, generation: &Arc<Generation>) -> bool {
        self.current
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, generation))
    }
}

pub(super) struct Shared {
    pub state: Mutex<State>,
    pub stopped: AtomicBool,
    pub ended: AtomicBool,
    wake: crossbeam_channel::Sender<()>,
}

impl Shared {
    pub fn new(wake: crossbeam_channel::Sender<()>) -> Self {
        Self {
            state: Mutex::new(State::default()),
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
