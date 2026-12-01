//! Explicitly failed startup is distinct from an abandoned recording.

use super::{Session, Stage, State, storage};
use std::{fs, io};

impl Session {
    /// Cancels only an original, unpublished startup with no recording evidence.
    /// Called after a failed attempt has closed its producers and writers. Generic
    /// drop/crash recovery must never use this explicit startup-only boundary.
    pub(crate) fn cancel_empty_startup(&self) -> io::Result<bool> {
        let mut state = self.lock()?;
        if self.0.abandoned || state.stage != Stage::Recording || state.publication.is_some() {
            return Ok(false);
        }
        let working = storage::working(&self.0.descriptor);
        let metadata = fs::symlink_metadata(&working)?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() || is_reparse(&metadata) {
            return Ok(false);
        }
        // Even an empty header or an unknown entry is evidence to retain. This
        // inspects only the owned directory and never deletes recording data.
        if fs::read_dir(&working)?.next().transpose()?.is_some() {
            return Ok(false);
        }
        match fs::symlink_metadata(self.0.dir.join("checkpoint.json")) {
            Ok(_) => return Ok(false),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let next = State {
            stage: Stage::Acknowledged,
            publication: None,
        };
        storage::append_state(&self.0.dir, &next)?;
        *state = next;
        Ok(true)
    }
}

pub(super) fn is_reparse(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        let _ = metadata;
        false
    }
}

#[cfg(test)]
#[path = "startup/tests.rs"]
mod tests;
