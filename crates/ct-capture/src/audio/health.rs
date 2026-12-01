//! Explicit source failure is separate from normal producer EOF and encoder Stop.

use std::sync::{Arc, Mutex};

use super::AudioCaptureError;

/// Shared, bounded status for one audio source. Clones observe the same first error.
/// Reading or reporting status never closes the source or stops its consumer.
#[derive(Clone, Default)]
pub struct AudioHealth {
    state: Arc<Mutex<State>>,
}

#[derive(Default)]
struct State {
    closing: bool,
    failure: Option<AudioCaptureError>,
}

impl AudioHealth {
    /// Reports an already classified fatal source error. The first error wins.
    /// Reports after intentional closing starts cannot create a new failure.
    pub fn report(&self, error: AudioCaptureError) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if !state.closing && state.failure.is_none() {
            state.failure = Some(error);
        }
    }

    /// Returns the retained fatal error, if any; normal finite-source EOF has none.
    pub fn failure(&self) -> Option<AudioCaptureError> {
        self.state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .failure
            .clone()
    }

    /// Whether intentional teardown has started; a closing source is not reopened.
    pub(crate) fn is_closing(&self) -> bool {
        self.state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .closing
    }

    /// Marks intentional source teardown without clearing an earlier fatal error.
    /// This method releases the status lock before the caller closes/joins a source.
    pub fn begin_closing(&self) {
        self.state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .closing = true;
    }

    pub(super) fn report_cpal(&self, error: &cpal::Error) {
        use cpal::ErrorKind;
        // These CPAL notifications explicitly permit the stream to keep running.
        // Other errors make the requested recording unreliable even if its backend
        // has not terminated. The owner decides when to close and drain it.
        if !matches!(
            error.kind(),
            ErrorKind::Xrun | ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied
        ) {
            // A backend message need not include its category; preserve both.
            self.report(AudioCaptureError::Device(format!(
                "{:?}: {error}",
                error.kind()
            )));
        }
    }
}

#[cfg(test)]
#[path = "health/tests.rs"]
mod tests;
