//! Process-crash recovery. The application supplies its stable registry directory.
//!
//! A file lock, not a PID or timestamp, identifies active sessions. Originals are
//! retained after recovery. This establishes process-crash recovery, not a claim of
//! power-loss durability across arbitrary filesystems and storage hardware.

mod cursor;
mod registry;
mod repair;
mod session;
#[cfg(any(windows, test))]
mod startup;
mod storage;

#[cfg(test)]
#[path = "recovery/startup/fixture.rs"]
pub(crate) mod startup_fixture;

pub use cursor::{CursorPrefix, copy_cursor_prefix};
pub use registry::Registry;
pub use session::Session;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionPaths {
    pub media: PathBuf,
    pub cursor: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryState {
    Interrupted,
    PendingImport,
    /// A diagnostic payload; the application supplies the localized surrounding text.
    Unavailable(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryCandidate {
    pub id: String,
    pub output: PathBuf,
    pub state: RecoveryState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecoveryWarning {
    SidecarTruncated,
    SidecarMissing,
    SidecarInvalid,
    MediaInterrupted,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PublishedRecording {
    pub path: PathBuf,
    pub cursor_path: Option<PathBuf>,
    /// Kept for the editor's existing separate-webcam import path.
    pub webcam: Option<PathBuf>,
    pub session: Session,
    pub warnings: Vec<RecoveryWarning>,
}

impl PublishedRecording {
    /// Call only after the editor has durably checkpointed the imported recording.
    pub fn acknowledge(&self) -> std::io::Result<()> {
        self.session.acknowledge()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RecoveryError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Media(#[from] ct_media::MediaError),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Descriptor {
    version: u32,
    id: String,
    output: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Stage {
    Recording,
    Prepared,
    Published,
    Acknowledged,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Publication {
    path: PathBuf,
    cursor_path: Option<PathBuf>,
    #[serde(default)]
    webcam: Option<PathBuf>,
    #[serde(default)]
    warnings: Vec<RecoveryWarning>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct State {
    stage: Stage,
    publication: Option<Publication>,
}
