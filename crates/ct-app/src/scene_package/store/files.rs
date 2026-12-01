use super::invalid;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as platform;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;

/// Bytes keep native identifiers exact even in JSON consumers with binary64
/// numbers. File identity is integrity evidence, not authenticated provenance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Identity {
    platform: String,
    volume: [u8; 8],
    object: [u8; 16],
    created: [u8; 8],
}

pub(super) fn identity(file: &File) -> io::Result<Identity> {
    platform::identity(file)
}

pub(super) fn pin_directory(path: &Path) -> io::Result<Vec<File>> {
    platform::pin_directory(path)
}

pub(super) fn same_path(file: &File, path: &Path) -> io::Result<()> {
    if same_file::Handle::from_file(file.try_clone()?)? != same_file::Handle::from_path(path)? {
        return Err(invalid("render store path identity changed"));
    }
    Ok(())
}

pub(super) fn open_plain(path: &Path) -> io::Result<File> {
    let before = fs::symlink_metadata(path)?;
    if !before.is_file() || before.file_type().is_symlink() {
        return Err(invalid("render store entry is not an ordinary file"));
    }
    let file = platform::open_plain(path)?;
    if !file.metadata()?.is_file() {
        return Err(invalid("render store entry is not an ordinary file"));
    }
    same_path(&file, path)?;
    Ok(file)
}

/// Gives a directory this process built its final name, without replacing anything
/// that has the name already: the same rename through an open handle that
/// publishes an [`OwnedTemp`]. On other systems nothing publishes a directory yet.
pub(super) fn publish_directory(source: &Path, destination: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        let directory = platform::open_directory(source)?;
        platform::publish(&directory, source, destination)
    }
    #[cfg(not(windows))]
    {
        let _ = (source, destination);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "publishing a directory is not available on this platform",
        ))
    }
}

pub(super) struct OwnedTemp {
    file: File,
    path: PathBuf,
    published: bool,
}

impl OwnedTemp {
    pub fn new(root: &Path) -> io::Result<Self> {
        // Use tempfile only for exclusive randomized allocation. Its path-based
        // destructor is disabled; our cleanup retains exact file custody.
        let temporary = tempfile::Builder::new()
            .prefix(".ct-render-")
            .disable_cleanup(true)
            .make_in(root, platform::create)?;
        let (file, path) = temporary.into_parts();
        Ok(Self {
            file,
            path: path.to_path_buf(),
            published: false,
        })
    }

    pub fn file_mut(&mut self) -> &mut File {
        &mut self.file
    }

    pub fn publish(&mut self, destination: &Path) -> io::Result<()> {
        same_path(&self.file, &self.path)?;
        platform::publish(&self.file, &self.path, destination)?;
        self.published = true;
        Ok(())
    }
}

impl Drop for OwnedTemp {
    fn drop(&mut self) {
        if !self.published {
            platform::remove_owned(&self.file, &self.path);
        }
    }
}
