//! Preserve the original startup outcome while finalizing provably empty metadata.

use super::RecorderError;
use crate::{RecordingClock, recovery::Session};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread::JoinHandle;

pub(super) type Encoder = JoinHandle<Result<u64, RecorderError>>;

/// Keeps actual startup assembly behind one worker-ownership boundary.
/// The builder takes the encoder only for an explicit join or final Recorder.
pub(super) fn assemble<T>(
    clock: RecordingClock,
    stop: Arc<AtomicBool>,
    encoder: Encoder,
    build: impl FnOnce(&mut Option<Encoder>) -> T,
) -> T {
    let mut owner = PendingEncoder {
        clock,
        stop,
        encoder: Some(encoder),
    };
    build(&mut owner.encoder)
}

/// Owns the active writer until startup explicitly joins or transfers it.
struct PendingEncoder {
    clock: RecordingClock,
    stop: Arc<AtomicBool>,
    encoder: Option<Encoder>,
}

impl Drop for PendingEncoder {
    fn drop(&mut self) {
        let Some(encoder) = self.encoder.take() else {
            return;
        };
        self.clock.stop();
        self.stop.store(true, Ordering::Release);
        // Assembly runs on the startup caller, never this encoder. Finish its
        // writer and lease before reporting failure; preserve an existing unwind.
        let _ = encoder.join();
    }
}

pub(super) fn complete<T>(
    session: &Session,
    started: Result<T, RecorderError>,
) -> Result<T, RecorderError> {
    if started.is_err()
        && let Err(error) = session.cancel_empty_startup()
    {
        log::warn!("could not cancel empty recording startup: {error}");
    }
    started
}

#[cfg(test)]
#[path = "startup/tests.rs"]
mod tests;

/// Keep native acquisition behind one injected source-readiness boundary.
pub(super) fn with_window_check<T>(
    source: &super::CaptureSource,
    inspect: impl FnOnce(usize) -> Result<(), crate::win::window_target::WindowTargetError>,
    start: impl FnOnce() -> Result<T, super::RecorderError>,
) -> Result<T, super::RecorderError> {
    if let super::CaptureSource::Window(handle) = source {
        inspect(*handle)?;
    }
    start()
}

#[cfg(test)]
#[path = "startup/window_tests.rs"]
mod window_tests;

#[cfg(test)]
mod partial_tests;

#[cfg(test)]
mod join_tests;

#[cfg(test)]
mod error_controls;
