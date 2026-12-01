//! Portable, self-contained project archives. Only generated portable paths are
//! accepted, and a completed staging area is published without replacing files.

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use ct_model::Project;

mod archive;
mod dependencies;
mod preflight;

/// Bounds apply before allocating ZIP metadata and while copying each file.
/// Stored entries have no compression amplification; large recordings use ZIP64.
pub const MAX_FILES: usize = 100_000;
pub const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: u64 = 1024 * 1024 * 1024 * 1024;
pub const MAX_PROJECT_BYTES: u64 = 32 * 1024 * 1024;
const MAX_DIRECTORY_BYTES: u64 = 32 * 1024 * 1024;
const BUFFER_BYTES: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub completed_bytes: u64,
    pub total_bytes: u64,
    pub completed_files: usize,
    pub total_files: usize,
}

#[derive(Debug)]
pub enum PackageError {
    Io(io::Error),
    Zip(zip::result::ZipError),
    Project(ct_model::ProjectError),
    MissingFile(PathBuf),
    DestinationExists(PathBuf),
    Invalid(String),
    Cancelled,
}

impl fmt::Display for PackageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::Zip(error) => write!(f, "{error}"),
            Self::Project(error) => write!(f, "{error}"),
            Self::MissingFile(path) => write!(f, "missing file: {}", path.display()),
            Self::DestinationExists(path) => write!(f, "destination exists: {}", path.display()),
            Self::Invalid(reason) => write!(f, "invalid project package: {reason}"),
            Self::Cancelled => write!(f, "cancelled"),
        }
    }
}
impl std::error::Error for PackageError {}
impl From<io::Error> for PackageError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}
impl From<zip::result::ZipError> for PackageError {
    fn from(value: zip::result::ZipError) -> Self {
        Self::Zip(value)
    }
}
impl From<ct_model::ProjectError> for PackageError {
    fn from(value: ct_model::ProjectError) -> Self {
        Self::Project(value)
    }
}
type Result<T> = std::result::Result<T, PackageError>;

fn invalid(reason: &str) -> PackageError {
    PackageError::Invalid(reason.into())
}
fn project_file() -> String {
    format!("project.{}", ct_brand::PROJECT_EXT)
}
fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(PackageError::Cancelled)
    } else {
        Ok(())
    }
}

fn require_absent(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(PackageError::DestinationExists(path.into())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn destination(path: &Path) -> Result<PathBuf> {
    let name = path
        .file_name()
        .ok_or_else(|| invalid("destination has no file name"))?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let path = parent.canonicalize()?.join(name);
    require_absent(&path)?;
    Ok(path)
}

fn copy_bounded(
    source: &mut impl Read,
    target: &mut impl Write,
    size: u64,
    cancel: &AtomicBool,
    state: &mut Progress,
    progress: &mut impl FnMut(Progress),
) -> Result<()> {
    let mut buffer = vec![0; BUFFER_BYTES];
    let mut copied = 0u64;
    loop {
        check_cancel(cancel)?;
        let count = source.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        copied = copied
            .checked_add(count as u64)
            .ok_or_else(|| invalid("file too large"))?;
        if copied > size {
            return Err(invalid("file size changed or exceeds its declared size"));
        }
        target.write_all(&buffer[..count])?;
        state.completed_bytes += count as u64;
        progress(*state);
    }
    if copied != size {
        return Err(invalid("file size changed or is truncated"));
    }
    state.completed_files += 1;
    progress(*state);
    check_cancel(cancel)
}

/// Packages every nonempty project path, including unused media, input logs,
/// nested LUTs and disabled watermark images. Relative sources use the process
/// directory; normal loaded projects already hold absolute paths.
pub fn pack(
    project: &Project,
    destination_path: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(Progress),
) -> Result<()> {
    check_cancel(cancel)?;
    let destination = destination(destination_path)?;
    let (project, dependencies) = dependencies::collect(project, cancel)?;
    let json = project.to_json(None)?;
    if json.len() as u64 > MAX_PROJECT_BYTES {
        return Err(invalid("project JSON too large"));
    }
    // An invalid in-memory model must not produce a package that cannot reopen.
    Project::from_json(&json, None)?;
    let total_bytes = dependencies
        .iter()
        .try_fold(json.len() as u64, |total, file| {
            total
                .checked_add(file.size)
                .filter(|&sum| sum <= MAX_TOTAL_BYTES)
                .ok_or_else(|| invalid("package too large"))
        })?;
    let mut state = Progress {
        total_bytes,
        total_files: dependencies.len() + 1,
        ..Default::default()
    };
    progress(state);
    let mut staging = tempfile::Builder::new()
        .prefix(".ct-package-")
        .tempfile_in(destination.parent().unwrap())?;
    archive::write(
        &mut staging,
        json.as_bytes(),
        &dependencies,
        cancel,
        &mut state,
        &mut progress,
    )?;
    staging.as_file().sync_all()?;
    check_cancel(cancel)?;
    // persist_noclobber uses a platform-native atomic no-replace operation. The
    // temporary file is on the same filesystem as the requested destination.
    staging.persist_noclobber(&destination).map_err(|error| {
        if error.error.kind() == io::ErrorKind::AlreadyExists {
            PackageError::DestinationExists(destination.clone())
        } else {
            PackageError::Io(error.error)
        }
    })?;
    Ok(())
}

/// Extracts into a new destination directory. All bytes and references are
/// validated before an exclusive directory reservation publishes the completed
/// `project` subtree. Returns the project file ready for `Project::load`.
pub fn unpack(
    source: &Path,
    destination_path: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(Progress),
) -> Result<PathBuf> {
    check_cancel(cancel)?;
    let destination = destination(destination_path)?;
    let mut source = File::open(source)?;
    let count = preflight::check(&mut source, cancel)?;
    let mut archive = zip::ZipArchive::with_config(
        zip::read::Config {
            archive_offset: zip::read::ArchiveOffset::Known(0),
        },
        source,
    )?;
    if archive.len() != count {
        return Err(invalid("duplicate ZIP entries"));
    }
    let state = archive::inspect(&mut archive, cancel)?;
    progress(state);
    check_cancel(cancel)?;
    let staging = tempfile::Builder::new()
        .prefix(".ct-package-")
        .tempdir_in(destination.parent().unwrap())?;
    archive::extract(&mut archive, staging.path(), cancel, state, &mut progress)?;
    check_cancel(cancel)?;
    // create_dir is exclusive even if another process creates the destination
    // after the initial check. Renaming beneath our fresh reservation publishes
    // the whole tree together without relying on platform overwrite semantics.
    fs::create_dir(&destination).map_err(|error| {
        if error.kind() == io::ErrorKind::AlreadyExists {
            PackageError::DestinationExists(destination.clone())
        } else {
            PackageError::Io(error)
        }
    })?;
    let published = destination.join("project");
    if let Err(error) = fs::rename(staging.path(), &published) {
        let _ = fs::remove_dir(&destination);
        return Err(error.into());
    }
    Ok(published.join(project_file()))
}
