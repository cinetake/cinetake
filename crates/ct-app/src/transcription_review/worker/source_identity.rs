//! Background-only original-file identity. Never call `open` during UI paint.
//!
//! Hashing reads the complete original file once with bounded storage. Windows
//! keeps a read-share-only handle through decode/inference or view authority;
//! other platforms retain a handle and recheck metadata under the existing
//! stable-file assumption. This is not an adversarial path sandbox, content
//! monitoring service, or a deadline for blocking filesystem calls.
use super::SourceSnapshot;
use ct_model::transcript::FileFingerprint;
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

const CHUNK_BYTES: usize = 64 * 1024;

#[derive(Debug)]
pub(crate) struct SourcePin {
    file: File,
    snapshot: SourceSnapshot,
    fingerprint: FileFingerprint,
}

impl SourcePin {
    /// Reads input-sized data on the caller's owned background worker. The
    /// returned handle stays live until the caller relinquishes this authority.
    pub(crate) fn open(path: &Path, cancel: &AtomicBool) -> Result<Self, String> {
        check_cancelled(cancel)?;
        let snapshot = SourceSnapshot::capture(path)?;
        check_cancelled(cancel)?;
        let mut file = open_read(&snapshot.path)?;
        check_cancelled(cancel)?;
        if !held_matches(&file, &snapshot) || !snapshot.matches(path) {
            return Err("source changed".into());
        }
        let fingerprint = hash_original(&mut file, snapshot.length, cancel)?;
        let pin = Self {
            file,
            snapshot,
            fingerprint,
        };
        pin.verify(path, cancel)?;
        Ok(pin)
    }

    pub(crate) fn fingerprint(&self) -> &FileFingerprint {
        &self.fingerprint
    }

    pub(crate) fn snapshot(&self) -> &SourceSnapshot {
        &self.snapshot
    }

    /// Rechecks the held file and requested path, without rehashing. Metadata is
    /// a cache hint; the digest came from `open`, not from these observations.
    pub(crate) fn verify(&self, path: &Path, cancel: &AtomicBool) -> Result<(), String> {
        check_cancelled(cancel)?;
        let held = held_matches(&self.file, &self.snapshot);
        check_cancelled(cancel)?;
        let path_matches = self.snapshot.matches(path);
        check_cancelled(cancel)?;
        if !held || !path_matches {
            return Err("source changed".into());
        }
        Ok(())
    }
}

fn check_cancelled(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Acquire) {
        Err("cancelled".into())
    } else {
        Ok(())
    }
}

fn open_read(path: &Path) -> Result<File, String> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
        // Ordinary writes, truncation, rename and deletion are denied for the
        // lifetime of this pin, including through another name of the same file.
        options.share_mode(FILE_SHARE_READ);
    }
    options
        .open(path)
        .map_err(|_| "source read pin unavailable".into())
}

fn held_matches(file: &File, snapshot: &SourceSnapshot) -> bool {
    file.metadata().is_ok_and(|metadata| {
        metadata.is_file()
            && metadata.len() == snapshot.length
            && metadata.modified().ok() == Some(snapshot.modified)
            && metadata.created().ok() == snapshot.created
    })
}

fn hash_original(
    reader: &mut impl Read,
    expected_bytes: u64,
    cancel: &AtomicBool,
) -> Result<FileFingerprint, String> {
    let mut hash = Sha256::new();
    let mut buffer = [0_u8; CHUNK_BYTES];
    let mut bytes = 0_u64;
    loop {
        check_cancelled(cancel)?;
        let read = reader.read(&mut buffer);
        check_cancelled(cancel)?;
        let count = match read {
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            result => result.map_err(|_| "source read failed")?,
        };
        if count == 0 {
            break;
        }
        bytes = bytes
            .checked_add(count as u64)
            .filter(|count| *count <= expected_bytes)
            .ok_or("source changed")?;
        hash.update(&buffer[..count]);
    }
    if bytes != expected_bytes {
        return Err("source changed".into());
    }
    check_cancelled(cancel)?;
    Ok(FileFingerprint {
        sha256: format!("{:x}", hash.finalize()),
        bytes,
    })
}

#[cfg(test)]
#[path = "source_identity_tests.rs"]
mod tests;
