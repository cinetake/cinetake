//! One native reader owner with a bounded, latest-request-wins mailbox.

use std::sync::{Arc, atomic::Ordering};
use std::thread::JoinHandle;

use super::{AnalysisError, Report, Request};

mod run;
mod shared;
use shared::{Generation, Shared};

pub type Repaint = Arc<dyn Fn() + Send + Sync>;

/// Runtime job identity only, not source-byte or project identity.
#[derive(Clone)]
pub struct Ticket(Arc<Generation>);

#[derive(Debug, Clone)]
pub enum Status {
    Pending,
    Ready(Arc<Report>),
    Failed(Arc<WorkerError>),
    Cancelled,
    Stale,
}

#[derive(Debug, thiserror::Error)]
pub enum WorkerError {
    #[error(transparent)]
    Analysis(#[from] AnalysisError),
    #[error("could not start silence analysis worker: {0}")]
    Spawn(String),
    #[error("silence analysis worker failed; explicitly request again to retry")]
    WorkerFailed,
    #[error("silence analysis worker was stopped")]
    Stopped,
}

pub struct Worker {
    shared: Arc<Shared>,
    thread: JoinHandle<()>,
}

impl Worker {
    pub fn spawn(repaint: Repaint) -> Result<Self, WorkerError> {
        Self::start_using(repaint, super::analyze, |work| {
            std::thread::Builder::new()
                .name("silence-analysis".into())
                .spawn(work)
        })
    }

    /// Validation precedes invalidation and performs no source access.
    pub fn request(&self, request: Request) -> Result<Ticket, WorkerError> {
        request.validate()?;
        self.ensure_running()?;
        let generation = Arc::new(Generation::new(request));
        let previous = {
            let mut state = self.shared.lock();
            self.ensure_running()?;
            if let Some(current) = &state.current {
                current.cancelled.store(true, Ordering::Release);
            }
            (
                state.current.replace(generation.clone()),
                state.pending.replace(generation.clone()),
                state.result.take(),
            )
        };
        // Only bounded pure-Rust result/request data can be released here.
        drop(previous);
        self.shared.wake();
        Ok(Ticket(generation))
    }

    /// Stale or foreign tickets never cancel the current request.
    pub fn cancel(&self, ticket: &Ticket) -> bool {
        let previous = {
            let mut state = self.shared.lock();
            if !state.is_current(&ticket.0) {
                return false;
            }
            ticket.0.cancelled.store(true, Ordering::Release);
            (state.pending.take(), state.result.take())
        };
        drop(previous);
        self.shared.wake();
        true
    }

    /// Contention reports Pending. This method never opens sources or waits for
    /// native calls. A stale ticket cannot observe another request's result.
    pub fn status(&self, ticket: &Ticket) -> Status {
        let state = match self.shared.state.try_lock() {
            Ok(state) => state,
            Err(std::sync::TryLockError::Poisoned(error)) => error.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return Status::Pending,
        };
        if !state.is_current(&ticket.0) {
            return Status::Stale;
        }
        if ticket.0.cancelled.load(Ordering::Acquire) {
            return Status::Cancelled;
        }
        if let Err(error) = self.ensure_running() {
            return Status::Failed(Arc::new(error));
        }
        match &state.result {
            Some(Ok(report)) => Status::Ready(report.clone()),
            Some(Err(error)) => Status::Failed(error.clone()),
            None => Status::Pending,
        }
    }

    pub fn stop(&self) {
        self.shared.stop();
    }

    /// Observation only; the UI never needs to wait for completion.
    pub fn is_finished(&self) -> bool {
        self.thread.is_finished()
    }

    /// Native admission guard, independent of ticket visibility. Cancelled and
    /// stale analyzers still count until their native cleanup has retired.
    pub fn is_busy(&self) -> bool {
        let state = match self.shared.state.try_lock() {
            Ok(state) => state,
            Err(std::sync::TryLockError::Poisoned(error)) => error.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return true,
        };
        state.pending.is_some() || state.active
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

    fn start_using(
        repaint: Repaint,
        analyzer: impl FnMut(&Request, &dyn Fn() -> bool) -> Result<Report, AnalysisError>
        + Send
        + 'static,
        launch: impl FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>>,
    ) -> Result<Self, WorkerError> {
        let (wake, receiver) = crossbeam_channel::bounded(1);
        let shared = Arc::new(Shared::new(wake));
        let work = shared.clone();
        let thread = launch(Box::new(move || {
            run::worker(work, receiver, repaint, analyzer)
        }))
        .map_err(|error| WorkerError::Spawn(error.to_string()))?;
        Ok(Self { shared, thread })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop();
        // Dropping JoinHandle detaches. Native ownership stays on the worker.
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod interleavings;
