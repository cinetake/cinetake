use super::{Error, Report, Request};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};

pub type Repaint = Arc<dyn Fn() + Send + Sync>;

#[derive(Debug, Clone)]
pub enum Status {
    Pending,
    Ready(Arc<Report>),
    Failed(Arc<Error>),
    Cancelled,
}

pub struct Task {
    cancelled: Arc<AtomicBool>,
    state: Arc<Mutex<Status>>,
    thread: JoinHandle<()>,
}

impl Task {
    pub fn spawn(request: Request, repaint: Repaint) -> Result<Self, Error> {
        request.validate()?;
        Self::start_using(request, repaint, super::analyze)
    }

    fn start_using(
        request: Request,
        repaint: Repaint,
        analyzer: impl FnOnce(&Request, &dyn Fn() -> bool) -> Result<Report, Error> + Send + 'static,
    ) -> Result<Self, Error> {
        let cancelled = Arc::new(AtomicBool::new(false));
        let state = Arc::new(Mutex::new(Status::Pending));
        let signal = cancelled.clone();
        let output = state.clone();
        let thread = std::thread::Builder::new()
            .name("composition-silence-analysis".into())
            .spawn(move || {
                let result = catch_unwind(AssertUnwindSafe(|| {
                    analyzer(&request, &|| signal.load(Ordering::Acquire))
                }));
                let status = if signal.load(Ordering::Acquire) {
                    Status::Cancelled
                } else {
                    match result {
                        Ok(Ok(report)) => Status::Ready(Arc::new(report)),
                        Ok(Err(Error::Cancelled)) => Status::Cancelled,
                        Ok(Err(error)) => Status::Failed(Arc::new(error)),
                        Err(_) => Status::Failed(Arc::new(Error::Worker)),
                    }
                };
                *output.lock().unwrap_or_else(|error| error.into_inner()) = status;
                let _ = catch_unwind(AssertUnwindSafe(|| repaint()));
            })
            .map_err(|error| Error::Source(super::detail(error)))?;
        Ok(Self {
            cancelled,
            state,
            thread,
        })
    }

    pub fn status(&self) -> Status {
        if self.cancelled.load(Ordering::Acquire) {
            return Status::Cancelled;
        }
        let state = match self.state.try_lock() {
            Ok(state) => state,
            Err(std::sync::TryLockError::Poisoned(error)) => error.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return Status::Pending,
        };
        if self.cancelled.load(Ordering::Acquire) {
            Status::Cancelled
        } else {
            state.clone()
        }
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
    /// Actual thread retirement, after analyzer/native unwind and notification.
    pub fn is_finished(&self) -> bool {
        self.thread.is_finished()
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        self.cancel(); /* JoinHandle drop detaches; worker retains native ownership. */
    }
}

#[cfg(test)]
mod tests;
