//! Startup must retain the native worker's failure before any encoder is opened.

use std::time::{Duration, Instant};

use super::RecorderError;
use crate::win::{GrabbedFrame, ScreenGrabber};

pub(super) fn wait(
    grabber: &mut ScreenGrabber,
    timeout: Duration,
) -> Result<GrabbedFrame, RecorderError> {
    let start = Instant::now();
    loop {
        // Only join a worker that has already ended. Do not turn startup polling
        // into an unbounded wait on a live native capture thread.
        if grabber.has_ended() {
            grabber.finish().map_err(RecorderError::Capture)?;
            return Err(RecorderError::NoFrames);
        }
        if let Some(frame) = grabber.latest.lock().ok().and_then(|frame| frame.clone()) {
            return Ok(frame);
        }
        if start.elapsed() >= timeout {
            return Err(RecorderError::NoFrames);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[cfg(test)]
#[path = "first_frame/tests.rs"]
mod tests;
