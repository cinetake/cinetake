//! Recording: screen (monitor, window or region), webcam, microphone, system audio,
//! and the cursor/input log used for cursor effects; voice narration.
//!
//! Native screen and webcam recording is implemented only on Windows. Clock,
//! encoding and synthetic-source APIs are shared; recorder types and native webcam
//! opening are Windows-only until macOS and Linux backends are implemented.

pub mod audio;
pub mod clock;
pub mod encoders;
#[cfg(any(windows, test))]
mod finish_trace;
pub mod markers;
#[cfg(windows)]
mod mf;
#[cfg(windows)]
pub mod recorder;
pub mod recovery;
pub mod region;
pub mod session;
pub mod voice;
pub mod webcam;
#[cfg(windows)]
pub mod win;

pub use clock::RecordingClock;

/// High output rate offered by the recorder. Distinct source updates are not guaranteed.
pub const HIGH_OUTPUT_FPS: u32 = 120;

/// Screen update policy for this successfully started recorder, independent of delivered FPS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenCadence {
    Default,
    Requested(u32),
    OutputOnly(u32),
}
#[cfg(windows)]
pub use recorder::{
    CaptureSource, Recorder, RecorderError, Recording, RecordingSettings, WebcamSettings,
};
pub use voice::{VoiceError, VoiceRecorder, VoiceRecording};
pub use webcam::{
    CameraDevice, CameraFrame, CameraMode, CameraResolution, CameraState, Webcam, WebcamError,
    WebcamRecorder, WebcamRecording,
};
