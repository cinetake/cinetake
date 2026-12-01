use super::{Result, io_error, require};
use std::{
    fs::{self, File, Metadata},
    io,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(PartialEq, Eq)]
struct Observation {
    len: u64,
    modified: SystemTime,
    created: Option<SystemTime>,
}
impl Observation {
    fn new(metadata: &Metadata) -> Result<Self> {
        require(
            metadata.is_file(),
            "IO-001",
            "",
            "Selected archive is not a regular file",
        )?;
        Ok(Self {
            len: metadata.len(),
            modified: metadata.modified().map_err(io_error)?,
            created: metadata.created().ok(),
        })
    }
}

pub(super) struct Pinned {
    pub file: File,
    pub observed_len: u64,
    observation: Observation,
    identity: same_file::Handle,
    path: PathBuf,
    canonical: PathBuf,
    _ancestors: Vec<File>,
}
impl Pinned {
    pub fn open(path: &Path) -> Result<Self> {
        check_path(path).map_err(io_error)?;
        let ancestors = pin_ancestors(path).map_err(io_error)?;
        let file = open_plain(path).map_err(io_error)?;
        let observation = Observation::new(&file.metadata().map_err(io_error)?)?;
        // Separate compressed-byte budget. This is an operational refusal, not a
        // claim that a larger otherwise-valid archive violates the ZIP format.
        if observation.len > 22 * 1024 * 1024 * 1024 {
            return Err(super::Report::blocked(super::Issue::refusal(
                "LIMIT-001",
                "",
                "Selected archive exceeds this reader's 22 GiB input limit",
            )));
        }
        let identity =
            same_file::Handle::from_file(file.try_clone().map_err(io_error)?).map_err(io_error)?;
        let canonical = fs::canonicalize(path).map_err(io_error)?;
        check_path(&canonical).map_err(io_error)?;
        let result = Self {
            observed_len: observation.len,
            file,
            observation,
            identity,
            path: path.into(),
            canonical,
            _ancestors: ancestors,
        };
        result.check()?;
        Ok(result)
    }
    pub fn len(&self) -> u64 {
        self.observed_len
    }
    pub fn check(&self) -> Result<()> {
        require(
            Observation::new(&self.file.metadata().map_err(io_error)?)? == self.observation,
            "IO-002",
            "",
            "Archive metadata changed",
        )?;
        for name in [&self.path, &self.canonical] {
            let current = open_plain(name).map_err(io_error)?;
            require(
                Observation::new(&current.metadata().map_err(io_error)?)? == self.observation
                    && same_file::Handle::from_file(current).map_err(io_error)? == self.identity,
                "IO-002",
                "",
                "Archive identity or metadata changed",
            )?;
        }
        Ok(())
    }
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

#[cfg(windows)]
fn check_path(path: &Path) -> io::Result<()> {
    use std::{
        os::windows::ffi::OsStrExt,
        path::{Component, Prefix},
    };
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    if !path.is_absolute() || path.as_os_str().encode_wide().count() > 32760 {
        return Err(invalid("Choose an absolute local archive path"));
    }
    let mut parts = path.components();
    let drive = match parts.next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(d) | Prefix::VerbatimDisk(d) if d.is_ascii_alphabetic() => d,
            _ => return Err(invalid("Network/device archive paths are unsupported")),
        },
        _ => return Err(invalid("Archive requires a local drive path")),
    };
    if !matches!(parts.next(), Some(Component::RootDir)) {
        return Err(invalid("Drive-relative archive path"));
    }
    for (index, part) in parts.enumerate() {
        let Component::Normal(name) = part else {
            return Err(invalid("Archive path traversal is unsupported"));
        };
        let name = name
            .to_str()
            .ok_or_else(|| invalid("Archive path is not Unicode"))?;
        if index >= 128
            || name.ends_with(['.', ' '])
            || name.chars().any(|c| c < ' ' || "<>:\"/\\|?*".contains(c))
        {
            return Err(invalid("Unsupported archive path component"));
        }
        let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
        let numbered = stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|n| {
                matches!(
                    n,
                    "1" | "2"
                        | "3"
                        | "4"
                        | "5"
                        | "6"
                        | "7"
                        | "8"
                        | "9"
                        | "\u{b9}"
                        | "\u{b2}"
                        | "\u{b3}"
                )
            });
        if numbered
            || matches!(
                stem.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            )
        {
            return Err(invalid("Archive device name is unsupported"));
        }
    }
    let root = [u16::from(drive), b':' as u16, b'\\' as u16, 0];
    // SAFETY: root is a terminated UTF16 local drive root.
    if !matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 5 | 6) {
        return Err(invalid("Archive volume is not local"));
    }
    Ok(())
}

#[cfg(windows)]
fn metadata(file: &File) -> io::Result<Metadata> {
    use std::os::windows::{fs::MetadataExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::*;
    // SAFETY: File retains the handle for the entire call.
    if unsafe { GetFileType(file.as_raw_handle()) } != FILE_TYPE_DISK {
        return Err(invalid("Archive is not a disk file"));
    }
    let metadata = file.metadata()?;
    if metadata.file_attributes()
        & (FILE_ATTRIBUTE_REPARSE_POINT
            | FILE_ATTRIBUTE_DEVICE
            | FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_OPEN
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
        != 0
    {
        return Err(invalid(
            "Reparse/offline/recall archive resources are unsupported",
        ));
    }
    Ok(metadata)
}

#[cfg(windows)]
fn open_plain(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::*;
    let file = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    if !metadata(&file)?.is_file() {
        return Err(invalid("Archive is not a regular file"));
    }
    Ok(file)
}

#[cfg(windows)]
fn pin_ancestors(path: &Path) -> io::Result<Vec<File>> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::*;
    let parent = path
        .parent()
        .ok_or_else(|| invalid("Archive has no parent"))?;
    let mut pins = Vec::new();
    for ancestor in parent.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let file = fs::OpenOptions::new()
            .read(true)
            .access_mode(FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(ancestor)?;
        if !metadata(&file)?.is_dir() {
            return Err(invalid("Archive ancestor is not an ordinary directory"));
        }
        pins.push(file);
    }
    Ok(pins)
}

#[cfg(not(windows))]
fn check_path(_: &Path) -> io::Result<()> {
    Err(invalid(
        "Pinned shotlist archive review is currently implemented only on Windows",
    ))
}
#[cfg(not(windows))]
fn open_plain(_: &Path) -> io::Result<File> {
    Err(invalid(
        "Pinned shotlist archive review is currently implemented only on Windows",
    ))
}
#[cfg(not(windows))]
fn pin_ancestors(_: &Path) -> io::Result<Vec<File>> {
    Err(invalid(
        "Pinned shotlist archive review is currently implemented only on Windows",
    ))
}
