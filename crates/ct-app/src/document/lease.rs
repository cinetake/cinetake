//! Cross-instance ownership of one checkpoint name, independent of its replaceable payload.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const ROOT: &str = ".ct-autosave-owners";
const PENDING: &str = ".ct-promote-";

// The checkpoint's parent may be a directory alias. Only this protocol's own
// metadata components must be ordinary entries, never reparse redirections.
fn ordinary(path: &Path, directory: bool) -> io::Result<bool> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(err),
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(io::Error::other(
                "unexpected reparse point in checkpoint metadata",
            ));
        }
    }
    if (directory && meta.is_dir()) || (!directory && meta.is_file()) {
        Ok(true)
    } else {
        Err(io::Error::other("unexpected checkpoint metadata entry"))
    }
}

fn ensure_directory(path: &Path) -> io::Result<()> {
    match fs::create_dir(path) {
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
            if ordinary(path, true)? {
                Ok(())
            } else {
                Err(err)
            }
        }
        result => result,
    }
}

fn lock(path: &Path) -> io::Result<File> {
    ordinary(path, false)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    file.try_lock().map_err(|err| match err {
        fs::TryLockError::WouldBlock => {
            io::Error::new(io::ErrorKind::WouldBlock, "project checkpoint in use")
        }
        fs::TryLockError::Error(err) => err,
    })?;
    if file.metadata()?.len() != 0 {
        return Err(io::Error::other("unexpected contents in checkpoint lock"));
    }
    Ok(file)
}

fn directory(path: &Path) -> io::Result<PathBuf> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("invalid checkpoint path"))?;
    let absolute = std::path::absolute(path)?;
    let parent = absolute
        .parent()
        .ok_or_else(|| io::Error::other("missing checkpoint parent"))?;
    Ok(parent.join(ROOT).join(name))
}

/// Only the actual parent is a recovery directory: a child or a hardlinked
/// payload elsewhere does not inherit that classification. Native identities
/// preserve directory aliases and the filesystem's own case rules.
fn recognized_parent(path: &Path, directories: &[PathBuf]) -> io::Result<bool> {
    if directories.is_empty() {
        return Ok(false);
    }
    let absolute = std::path::absolute(path)?;
    let parent = absolute
        .parent()
        .ok_or_else(|| io::Error::other("missing checkpoint parent"))?;
    let identity = same_file::Handle::from_path(parent)?;
    let mut unresolved = None;
    for directory in directories {
        match same_file::Handle::from_path(directory) {
            Ok(candidate) if candidate == identity => return Ok(true),
            Ok(_) => {}
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) => {}
            Err(error) => unresolved = Some(error),
        }
    }
    // A later positive identity is decisive, but an unknown identity must not
    // silently authorize an ordinary save into disposable recovery storage.
    match unresolved {
        Some(error) => Err(error),
        None => Ok(false),
    }
}

/// Read-only admission for the explicitly new ordinary-file save route.
pub(super) fn managed_parent(path: &Path, directories: &[PathBuf]) -> io::Result<bool> {
    let directory = directory(path)?;
    Ok(ordinary(directory.parent().expect("lease root"), true)?
        || recognized_parent(path, directories)?)
}

pub(super) struct Lease {
    directory: PathBuf,
    file: Option<File>,
}

impl Lease {
    pub(super) fn acquire(path: &Path) -> io::Result<Self> {
        let directory = directory(path)?;
        let root = directory.parent().expect("checkpoint lease root");
        ensure_directory(root)?;
        let lease = Self::lock_directory(directory)?;
        lease.recover_incomplete()?;
        Ok(lease)
    }

    /// Saves in managed or designated recovery directories share their name locks.
    /// Legacy folders need their first protocol root before explicit publication.
    /// Ordinary project directories do not acquire recovery metadata merely by saving.
    pub(super) fn for_save(path: &Path, directories: &[PathBuf]) -> io::Result<Option<Self>> {
        let directory = directory(path)?;
        let root = directory.parent().expect("checkpoint lease root");
        if !ordinary(root, true)? {
            if !recognized_parent(path, directories)? {
                return Ok(None);
            }
            ensure_directory(root)?;
        }
        Self::lock_directory(directory).map(Some)
    }

    fn lock_directory(directory: PathBuf) -> io::Result<Self> {
        let root = directory.parent().expect("checkpoint lease root");
        // Acquiring and unlinking named locks both hold this stable, never removed
        // gate. No contender can keep a stale unlinked lock across a later owner.
        let gate = lock(&root.join("gate"))?;
        ensure_directory(&directory)?;
        let file = lock(&directory.join("owner"))?;
        let lease = Self {
            directory,
            file: Some(file),
        };
        drop(gate);
        Ok(lease)
    }

    /// A completed intent protects a saved project from recovery. Further ordinary
    /// saves retain it; they must not try to adopt it as a checkpoint again.
    pub(super) fn promoted(&self) -> io::Result<bool> {
        match Self::promotion_stage(&self.directory)? {
            Some(stage) => Ok(!ordinary(&stage, false)?),
            None => Ok(false),
        }
    }

    fn recover_incomplete(&self) -> io::Result<()> {
        if let Some(stage) = Self::promotion_stage(&self.directory)? {
            if !ordinary(&stage, false)? {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "checkpoint was saved as a project",
                ));
            }
            // Interrupted before atomic replacement. Retire the intent first.
            // A crash or error at any point leaves the old payload recoverable.
            fs::remove_file(self.directory.join("promotion"))?;
            fs::remove_file(stage)?;
        }
        Ok(())
    }

    pub(super) fn available(path: &Path) -> bool {
        Self::probe(path).unwrap_or(false)
    }

    fn probe(path: &Path) -> io::Result<bool> {
        let slot = directory(path)?;
        let root = slot.parent().expect("checkpoint lease root");
        if !ordinary(root, true)? || !ordinary(&slot, true)? {
            return Ok(true);
        }
        // Discovery is advisory and read-only. A different checkpoint publishing
        // or retiring its lease cannot hide this orphan for the entire app launch.
        let owner = slot.join("owner");
        let reader = if ordinary(&owner, false)? {
            match File::open(owner) {
                Ok(f) => Some(f),
                Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                Err(e) => return Err(e),
            }
        } else {
            None
        };
        if let Some(file) = &reader
            && (file.try_lock_shared().is_err() || file.metadata()?.len() != 0)
        {
            return Ok(false);
        }
        match Self::promotion_stage(&slot)? {
            None => Ok(true),
            Some(stage) => ordinary(&stage, false),
        }
    }

    pub(super) fn matches(&self, path: &Path) -> io::Result<bool> {
        let other = directory(path)?;
        if self.directory == other {
            return Ok(true);
        }
        if !other.try_exists()? {
            return Ok(false);
        }
        same_file::is_same_file(&self.directory, other)
    }

    fn promotion_stage(directory: &Path) -> io::Result<Option<PathBuf>> {
        let marker = directory.join("promotion");
        if !ordinary(&marker, false)? {
            return Ok(None);
        }
        let mut name = String::new();
        match File::open(marker) {
            Ok(file) => {
                file.take(129).read_to_string(&mut name)?;
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err),
        }
        let valid = name.strip_prefix(PENDING).is_some_and(|suffix| {
            !suffix.is_empty()
                && suffix.len() <= 64
                && suffix.bytes().all(|c| c.is_ascii_alphanumeric())
        });
        if !valid {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid checkpoint promotion",
            ));
        }
        Ok(Some(directory.join(name)))
    }

    /// The JSON uses the actual destination's parent. Keep an intent before the
    /// atomic rename. Its uniquely named stage exists until that rename succeeds.
    pub(super) fn promote(&self, path: &Path, json: &str) -> io::Result<()> {
        self.recover_incomplete()?;
        let mut stage = tempfile::Builder::new()
            .prefix(PENDING)
            .tempfile_in(&self.directory)?;
        stage.write_all(json.as_bytes())?;
        stage.as_file().sync_all()?;
        let (file, stage) = stage.keep().map_err(|e| e.error)?;
        drop(file);
        let marker = self.directory.join("promotion");
        let prepare = || -> io::Result<()> {
            let mut record = tempfile::NamedTempFile::new_in(&self.directory)?;
            let name = stage
                .file_name()
                .and_then(|s| s.to_str())
                .expect("ASCII stage name");
            record.write_all(name.as_bytes())?;
            record.as_file().sync_all()?;
            record.persist_noclobber(&marker).map_err(|e| e.error)?;
            Ok(())
        };
        if let Err(err) = prepare() {
            let _ = fs::remove_file(&stage);
            return Err(err);
        }
        if let Err(err) = fs::rename(&stage, path) {
            if fs::remove_file(marker).is_ok() {
                let _ = fs::remove_file(stage);
            }
            return Err(err);
        }
        Ok(())
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        let root = self.directory.parent().expect("checkpoint lease root");
        if let Ok(_gate) = lock(&root.join("gate")) {
            drop(self.file.take());
            let _ = fs::remove_file(self.directory.join("owner"));
            // A completed promotion marker deliberately retains this directory.
            let _ = fs::remove_dir(&self.directory);
        }
    }
}

#[cfg(test)]
mod promotion_failures;
