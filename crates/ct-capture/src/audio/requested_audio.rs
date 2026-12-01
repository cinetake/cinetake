//! Startup policy for the optional system-audio request.

use super::AudioCaptureError;

/// Opens a requested source lazily; disabled requests never touch a backend.
/// An unavailable requested source is an error, never a silently omitted track.
pub(crate) fn open_requested_system_audio<T>(
    requested: bool,
    open: impl FnOnce() -> Result<T, AudioCaptureError>,
) -> Result<Option<T>, AudioCaptureError> {
    if !requested {
        return Ok(None);
    }
    open().map(Some)
}

#[cfg(test)]
#[path = "requested_audio/tests.rs"]
mod tests;
