//! Staging of an admitted package (spec 13.1, step 3): every listed file is written
//! into a new private directory, from the pinned archive that was admitted.
//!
//! Each file and directory is created exclusively by this run, so nothing that
//! existed before is followed, replaced or written through. Bytes are counted while
//! writing; size, CRC-32 and SHA-256 are compared with the admitted inventory. The
//! staged files stay open and closed to other writers for as long as [`Staged`]
//! lives, so the bytes that were checked are the bytes a later step reads. On
//! failure this run removes what it created and nothing else, and says what it
//! could not remove.

use super::{Admitted, Issue, Report};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

#[cfg(test)]
mod tests;

/// The directory inside a staging root that holds the package's files, at their
/// package paths.
pub const PACKAGE: &str = "package";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub files_done: u32,
    pub files_total: u32,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

/// A staged package. Dropping it closes the files and leaves them on disk; call
/// [`Staged::remove`] to take them away.
#[derive(Debug)]
pub struct Staged {
    root: PathBuf,
    /// Package path and staged file, in inventory order.
    files: Vec<(String, PathBuf)>,
    /// Everything this run created below `root`, in the order of creation.
    created: Vec<PathBuf>,
    /// Held open without write sharing: no other handle can change or replace a
    /// staged file while this value lives.
    held: Vec<File>,
}

/// Why staging failed, and what of this run's own data is still on disk.
#[derive(Debug)]
pub struct Failure {
    pub report: Report,
    pub left_behind: Vec<PathBuf>,
}

impl Staged {
    /// The new private directory this run created.
    pub fn root(&self) -> &Path {
        &self.root
    }
    /// The directory of the package's files.
    pub fn package(&self) -> PathBuf {
        self.root.join(PACKAGE)
    }
    /// The staged file of a package path.
    pub fn file(&self, package_path: &str) -> Option<&Path> {
        self.files
            .iter()
            .find(|(path, _)| path == package_path)
            .map(|(_, staged)| staged.as_path())
    }
    /// Removes what this run created, files first, and the root if it is then
    /// empty. Returns what could not be removed; nothing else is touched.
    pub fn remove(mut self) -> Vec<PathBuf> {
        self.held.clear();
        let root = std::mem::take(&mut self.root);
        remove_created(&root, std::mem::take(&mut self.created))
    }
}

/// Stages every listed file of `admitted` into a new directory below `parent`, which
/// must exist and should be private to the application.
pub fn stage(
    admitted: &Admitted,
    parent: &Path,
    cancel: &AtomicBool,
    progress: impl Fn(Progress),
) -> Result<Staged, Failure> {
    let fail = |code: &str, at: &str, message: String| Failure {
        report: Report::blocked(Issue::error(code, at, message)),
        left_behind: Vec::new(),
    };
    // A fresh name nobody else knows; creation fails rather than reuse a directory.
    let root = tempfile::Builder::new()
        .prefix("scene-package-")
        .tempdir_in(parent)
        .map_err(|error| {
            fail(
                "IO-010",
                "",
                format!("Cannot create a staging directory: {error}"),
            )
        })?
        .keep();
    let mut staged = Staged {
        root,
        files: Vec::new(),
        created: Vec::new(),
        held: Vec::new(),
    };
    match write_all(admitted, &mut staged, cancel, &progress) {
        Ok(()) => Ok(staged),
        Err(report) => Err(Failure {
            report,
            left_behind: staged.remove(),
        }),
    }
}

fn write_all(
    admitted: &Admitted,
    staged: &mut Staged,
    cancel: &AtomicBool,
    progress: &impl Fn(Progress),
) -> Result<(), Report> {
    let io = |at: &str, error: io::Error| {
        Report::blocked(Issue::error(
            "IO-010",
            at,
            format!("Cannot write the staged file: {error}"),
        ))
    };
    let package = staged.root.join(PACKAGE);
    create_directory(&package, &mut staged.created).map_err(|error| io("", error))?;
    let listed = &admitted.manifest.files;
    let total = Progress {
        files_done: 0,
        files_total: listed.len() as u32,
        bytes_done: 0,
        bytes_total: listed.iter().map(|file| file.bytes).sum(),
    };
    let mut done = total;
    progress(done);
    for file in listed {
        if cancel.load(Ordering::Acquire) {
            return Err(Report::blocked(Issue::refusal(
                "CANCELLED",
                "",
                "Staging cancelled",
            )));
        }
        // Admission holds every listed path to the canonical form: ASCII segments
        // without dots at their ends, no device names, at most eight of them.
        let mut target = package.clone();
        let mut segments = file.path.split('/').peekable();
        while let Some(segment) = segments.next() {
            target.push(segment);
            if segments.peek().is_some() && !staged.created.contains(&target) {
                create_directory(&target, &mut staged.created)
                    .map_err(|error| io(&file.path, error))?;
            }
        }
        let mut output = create_file(&target).map_err(|error| io(&file.path, error))?;
        staged.created.push(target.clone());
        let mut written = 0u64;
        admitted.read_listed(file, cancel, |part| {
            written += part.len() as u64;
            if written > file.bytes {
                return Err(io::Error::other("more bytes than the inventory lists"));
            }
            output.write_all(part)?;
            progress(Progress {
                bytes_done: done.bytes_done + written,
                ..done
            });
            Ok(())
        })?;
        output.flush().map_err(|error| io(&file.path, error))?;
        done.files_done += 1;
        done.bytes_done += written;
        progress(done);
        staged.files.push((file.path.clone(), target));
        staged.held.push(output);
    }
    Ok(())
}

/// A directory this run creates: it must not exist, and what was created must be a
/// plain directory, not something that leads elsewhere.
fn create_directory(path: &Path, created: &mut Vec<PathBuf>) -> io::Result<()> {
    fs::create_dir(path)?;
    created.push(path.to_owned());
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(io::Error::other(
            "staging directory is not a plain directory",
        ));
    }
    Ok(())
}

/// A file this run creates: it must not exist. The handle allows other readers and
/// no other writer, and never opens through a link or reparse point.
fn create_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
        };
        options
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("staged file is not a regular file"));
    }
    Ok(file)
}

/// Removes this run's files and directories, the last created first, then the root.
/// A directory that still holds something foreign stays, and is reported.
pub(super) fn remove_created(root: &Path, created: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut left = Vec::new();
    for path in created.into_iter().rev() {
        let removed = match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_dir() => fs::remove_dir(&path),
            Ok(_) => fs::remove_file(&path),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        };
        if removed.is_err() {
            left.push(path);
        }
    }
    if !root.as_os_str().is_empty() && fs::remove_dir(root).is_err() && root.exists() {
        left.push(root.to_owned());
    }
    left
}
