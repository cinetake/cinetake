//! Explicit peak-only microphone checks; native acquisition and retirement stay off UI.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, bounded};

const SAMPLE_INTERVAL: Duration = Duration::from_millis(33);
static NATIVE_LEASE: LazyLock<Arc<AtomicBool>> = LazyLock::new(|| Arc::new(AtomicBool::new(false)));

/// Includes a cancelled native open/close whose dialog has already been dropped.
/// Recording admission must check this as well as its dialog's own controller.
pub fn is_busy() -> bool {
    NATIVE_LEASE.load(Ordering::Acquire)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Status {
    #[default]
    Idle,
    Opening,
    Monitoring,
    Stopping,
    Failed,
}

/// A worker-local source. It need not be Send: open, sampling and Drop all happen
/// on the same worker. Test implementations must not access physical devices.
#[doc(hidden)]
pub trait Meter {
    fn take_peak(&mut self) -> f32;
    fn failure(&self) -> Option<String> {
        None
    }
}

impl Meter for ct_capture::audio::AudioCapture {
    fn take_peak(&mut self) -> f32 {
        ct_capture::audio::AudioCapture::take_peak(self)
    }

    fn failure(&self) -> Option<String> {
        self.health().failure().map(|error| error.to_string())
    }
}

type Open = dyn Fn(Option<String>) -> Result<Box<dyn Meter>, String> + Send + Sync;

struct Backend {
    open: Box<Open>,
    lease: Arc<AtomicBool>,
}

struct Lease(Arc<AtomicBool>);

impl Lease {
    fn acquire(shared: &Arc<AtomicBool>) -> Option<Self> {
        shared
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Self(Arc::clone(shared)))
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

#[derive(Default)]
struct Signals {
    cancelled: AtomicBool,
    monitoring: AtomicBool,
    peak: AtomicU32,
    error: Mutex<Option<String>>,
}

impl Signals {
    fn fail(&self, message: String) {
        *self.error.lock().unwrap_or_else(|error| error.into_inner()) = Some(detail(&message));
        self.peak.store(0, Ordering::Relaxed);
    }
}

struct Job {
    signals: Arc<Signals>,
    wake: Sender<()>,
    worker: JoinHandle<()>,
}

/// Poll while busy and request periodic UI repaint. A source change, uncheck,
/// dialog close or recording intent must call stop; no change restarts a check.
pub struct Controller {
    backend: Arc<Backend>,
    job: Option<Job>,
    status: Status,
    level: f32,
    error: Option<String>,
}

impl Default for Controller {
    fn default() -> Self {
        Self::from_backend(Arc::new(Backend {
            open: Box::new(|selected| {
                ct_capture::audio::monitor_microphone(selected.as_deref())
                    .map(|capture| Box::new(capture) as Box<dyn Meter>)
                    .map_err(|error| error.to_string())
            }),
            lease: Arc::clone(&NATIVE_LEASE),
        }))
    }
}

impl Controller {
    fn from_backend(backend: Arc<Backend>) -> Self {
        Self {
            backend,
            job: None,
            status: Status::Idle,
            level: 0.0,
            error: None,
        }
    }

    /// Device-free injection with a private lease, independent of native checks
    /// and other tests. The factory itself runs only after an explicit start.
    #[cfg(test)]
    #[doc(hidden)]
    pub fn with_opener<F>(open: F) -> Self
    where
        F: Fn(Option<String>) -> Result<Box<dyn Meter>, String> + Send + Sync + 'static,
    {
        Self::from_backend(Arc::new(Backend {
            open: Box::new(open),
            lease: Arc::new(AtomicBool::new(false)),
        }))
    }

    /// False means still owned by a check or its teardown. The selected name is
    /// captured for this attempt; None explicitly requests the default input.
    pub fn start(&mut self, selected: Option<String>) -> bool {
        if self.job.is_some() {
            return false;
        }
        let Some(lease) = Lease::acquire(&self.backend.lease) else {
            return false;
        };
        self.status = Status::Opening;
        self.level = 0.0;
        self.error = None;
        let signals = Arc::new(Signals::default());
        let work_signals = Arc::clone(&signals);
        let backend = Arc::clone(&self.backend);
        let (wake, wait) = bounded(1);
        match thread::Builder::new()
            .name("ct-microphone-check".into())
            .spawn(move || run(backend, work_signals, wait, selected, lease))
        {
            Ok(worker) => {
                self.job = Some(Job {
                    signals,
                    wake,
                    worker,
                })
            }
            Err(error) => {
                // The unstarted closure drops its lease; it never owned a device.
                self.status = Status::Failed;
                self.error = Some(detail(&error.to_string()));
            }
        }
        true
    }

    /// Immediate UI revocation. Native open is not interruptible; a late source
    /// is dropped on its worker before the lease can become available again.
    pub fn stop(&mut self) {
        self.level = 0.0;
        self.error = None;
        self.status = if let Some(job) = &self.job {
            job.signals.cancelled.store(true, Ordering::Release);
            let _ = job.wake.try_send(());
            Status::Stopping
        } else {
            Status::Idle
        };
    }

    /// Never joins a running worker or performs native device operations.
    pub fn poll(&mut self) {
        let Some(job) = &self.job else { return };
        let cancelled = job.signals.cancelled.load(Ordering::Acquire);
        if cancelled {
            self.level = 0.0;
            self.error = None;
            self.status = Status::Stopping;
        } else {
            self.error = job
                .signals
                .error
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .clone();
            self.level = finite_level(f32::from_bits(job.signals.peak.load(Ordering::Relaxed)));
            self.status = if self.error.is_some() {
                self.level = 0.0;
                Status::Failed
            } else if job.signals.monitoring.load(Ordering::Acquire) {
                Status::Monitoring
            } else {
                Status::Opening
            };
        }
        if job.worker.is_finished() {
            let job = self.job.take().expect("finished microphone worker");
            let result = job.worker.join();
            if !cancelled {
                // An error can arrive between the snapshot above and is_finished.
                self.error = job
                    .signals
                    .error
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .clone();
                if result.is_err() {
                    self.error = Some("Microphone check worker stopped unexpectedly".into());
                }
            }
            self.level = 0.0;
            self.status = if self.error.is_some() {
                Status::Failed
            } else {
                Status::Idle
            };
        }
    }

    pub fn has_worker(&self) -> bool {
        self.job.is_some()
    }

    pub fn is_busy(&self) -> bool {
        self.has_worker() || self.backend.lease.load(Ordering::Acquire)
    }

    pub fn level(&self) -> f32 {
        self.level
    }

    pub fn status(&self) -> Status {
        self.status
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.stop();
        // Dropping a JoinHandle detaches it. The worker retains its cancellation
        // signal, source and lease until native source Drop has actually returned.
    }
}

fn run(
    backend: Arc<Backend>,
    signals: Arc<Signals>,
    wait: Receiver<()>,
    selected: Option<String>,
    lease: Lease,
) {
    let _lease = lease;
    if signals.cancelled.load(Ordering::Acquire) {
        return;
    }
    let mut meter = match (backend.open)(selected) {
        Ok(meter) => meter,
        Err(error) => {
            signals.fail(error);
            return;
        }
    };
    while !signals.cancelled.load(Ordering::Acquire) {
        if let Some(error) = meter.failure() {
            signals.fail(error);
            break;
        }
        signals
            .peak
            .store(finite_level(meter.take_peak()).to_bits(), Ordering::Relaxed);
        signals.monitoring.store(true, Ordering::Release);
        if !matches!(
            wait.recv_timeout(SAMPLE_INTERVAL),
            Err(crossbeam_channel::RecvTimeoutError::Timeout)
        ) {
            break;
        }
    }
    signals.monitoring.store(false, Ordering::Release);
    signals.peak.store(0, Ordering::Relaxed);
    drop(meter);
    // _lease is deliberately dropped only after the source destructor returns.
}

fn finite_level(level: f32) -> f32 {
    if level.is_finite() {
        level.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn detail(message: &str) -> String {
    message.chars().take(512).collect()
}

#[cfg(test)]
mod tests;
