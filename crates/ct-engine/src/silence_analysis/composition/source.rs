//! Metadata observation only, not a content hash, strong file ID, lock or pin.
use super::Error;
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    pub path: PathBuf,
    canonical: PathBuf,
    length: u64,
    modified: SystemTime,
    created: Option<SystemTime>,
    #[cfg(windows)]
    windows: (u64, u32),
    #[cfg(unix)]
    unix: (u64, u64),
}

impl SourceFile {
    pub(crate) fn capture(path: &Path) -> Result<Self, Error> {
        let canonical = path
            .canonicalize()
            .map_err(|error| Error::Source(super::detail(error)))?;
        let metadata =
            fs::metadata(&canonical).map_err(|error| Error::Source(super::detail(error)))?;
        if !metadata.is_file() {
            return Err(Error::Source("audio input is not a regular file".into()));
        }
        #[cfg(windows)]
        let windows = {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x40 != 0 {
                return Err(Error::Unsupported);
            }
            (metadata.creation_time(), metadata.file_attributes())
        };
        #[cfg(unix)]
        let unix = {
            use std::os::unix::fs::MetadataExt;
            (metadata.dev(), metadata.ino())
        };
        Ok(Self {
            path: path.to_owned(),
            canonical,
            length: metadata.len(),
            modified: metadata
                .modified()
                .map_err(|error| Error::Source(super::detail(error)))?,
            created: metadata.created().ok(),
            #[cfg(windows)]
            windows,
            #[cfg(unix)]
            unix,
        })
    }

    /// Recheck the same path and metadata identity. Stable bytes between checks
    /// remain an explicit assumption; equal timestamps/length do not prove bytes.
    pub fn current(&self) -> bool {
        Self::capture(&self.path).is_ok_and(|current| current == *self)
    }
}
