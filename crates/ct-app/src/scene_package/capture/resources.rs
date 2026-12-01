//! File-backed dependencies from the model's shared inventory, plus actual fonts.
//! Windows pins deny writes/deletion until all capture owners retire. Other hosts
//! only have before/after identity+content checks; this is not an OS sandbox.
use super::*;
use std::{
    collections::BTreeSet,
    fs::{self, File, Metadata},
    io::{Read, Seek, SeekFrom},
    path::Path,
    sync::Mutex,
    time::SystemTime,
};

#[derive(PartialEq, Eq)]
struct Observation {
    len: u64,
    modified: SystemTime,
    created: Option<SystemTime>,
}
impl Observation {
    fn of(metadata: &Metadata) -> io::Result<Self> {
        if !metadata.is_file() {
            return Err(invalid("render resource is not a regular file"));
        }
        Ok(Self {
            len: metadata.len(),
            modified: metadata.modified()?,
            created: metadata.created().ok(),
        })
    }
}
pub(super) struct Pinned {
    path: PathBuf,
    canonical: PathBuf,
    file: Mutex<File>,
    identity: same_file::Handle,
    observed: Observation,
    _ancestors: Vec<File>,
}
impl Pinned {
    fn open(path: &Path) -> io::Result<Self> {
        check_path(path)?;
        let ancestors = pin_ancestors(path)?;
        let file = open(path)?;
        let observed = Observation::of(&file.metadata()?)?;
        let identity = same_file::Handle::from_file(file.try_clone()?)?;
        let canonical = fs::canonicalize(path)?;
        check_path(&canonical)?;
        let result = Self {
            path: path.into(),
            canonical,
            file: Mutex::new(file),
            identity,
            observed,
            _ancestors: ancestors,
        };
        result.names_current()?;
        Ok(result)
    }
    fn names_current(&self) -> io::Result<()> {
        for path in [&self.path, &self.canonical] {
            let current = open(path)?;
            if Observation::of(&current.metadata()?)? != self.observed
                || same_file::Handle::from_file(current)? != self.identity
            {
                return Err(changed());
            }
        }
        Ok(())
    }
    pub(super) fn record(&self, cancel: &AtomicBool) -> io::Result<ResourceRecord> {
        check_cancel(cancel)?;
        self.names_current()?;
        let mut file = self
            .file
            .lock()
            .map_err(|_| io::Error::other("resource hash lock poisoned"))?;
        if Observation::of(&file.metadata()?)? != self.observed {
            return Err(changed());
        }
        // Never hash through try_clone: cloned handles may share a seek cursor.
        file.seek(SeekFrom::Start(0))?;
        let mut hash = Sha256::new();
        let mut buffer = [0u8; 64 * 1024];
        let mut count = 0u64;
        loop {
            check_cancel(cancel)?;
            let read = file.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            count = count.checked_add(read as u64).ok_or_else(changed)?;
            if count > self.observed.len {
                return Err(changed());
            }
            hash.update(&buffer[..read]);
        }
        if count != self.observed.len || Observation::of(&file.metadata()?)? != self.observed {
            return Err(changed());
        }
        self.names_current()?;
        check_cancel(cancel)?;
        Ok(ResourceRecord {
            path: self
                .canonical
                .to_str()
                .ok_or_else(|| invalid("resource path is not UTF-8"))?
                .into(),
            bytes: count,
            sha256: format!("{:x}", hash.finalize()),
        })
    }
}

pub(super) fn collect(
    project: &Project,
    fonts: &[PathBuf],
    renderer_files: &[PathBuf],
) -> io::Result<Vec<Pinned>> {
    let mut paths = BTreeSet::new();
    project.clone().for_each_path_mut(|path| {
        if !path.as_os_str().is_empty() {
            paths.insert(path.clone());
        }
    });
    paths.extend(fonts.iter().chain(renderer_files).cloned());
    if paths.len() > MAX_RESOURCES {
        return Err(invalid("captured resource count limit"));
    }
    let mut pins = Vec::with_capacity(paths.len());
    // Keep each supplied alias pinned and checked, even when two aliases name one
    // file. Exact deterministic path order is part of this conservative identity.
    for path in paths {
        pins.push(Pinned::open(&path)?);
    }
    Ok(pins)
}

#[cfg(not(windows))]
fn check_path(path: &Path) -> io::Result<()> {
    if !path.is_absolute() || path.to_str().is_none() {
        return Err(invalid("resource needs an absolute Unicode path"));
    }
    if path
        .components()
        .any(|p| matches!(p, std::path::Component::ParentDir))
    {
        return Err(invalid("resource path contains parent traversal"));
    }
    Ok(())
}
#[cfg(not(windows))]
fn pin_ancestors(_path: &Path) -> io::Result<Vec<File>> {
    Ok(Vec::new())
}
#[cfg(not(windows))]
fn open(path: &Path) -> io::Result<File> {
    if fs::symlink_metadata(path)?.file_type().is_symlink() {
        return Err(invalid("resource symlink is unsupported"));
    }
    File::open(path)
}

#[cfg(windows)]
fn check_path(path: &Path) -> io::Result<()> {
    use std::{
        os::windows::ffi::OsStrExt,
        path::{Component, Prefix},
    };
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    if !path.is_absolute()
        || path.to_str().is_none()
        || path.as_os_str().encode_wide().count() > 32760
    {
        return Err(invalid("resource needs an absolute local Unicode path"));
    }
    let mut components = path.components();
    let drive = match components.next() {
        Some(Component::Prefix(p)) => match p.kind() {
            Prefix::Disk(d) | Prefix::VerbatimDisk(d) if d.is_ascii_alphabetic() => d,
            _ => return Err(invalid("network/device resources are unsupported")),
        },
        _ => return Err(invalid("resource needs a local drive path")),
    };
    if !matches!(components.next(), Some(Component::RootDir)) {
        return Err(invalid("drive-relative resource"));
    }
    let mut count = 0;
    for component in components {
        let Component::Normal(name) = component else {
            return Err(invalid("resource traversal is unsupported"));
        };
        let name = name
            .to_str()
            .ok_or_else(|| invalid("non-Unicode resource"))?;
        count += 1;
        if count > 128
            || (name.ends_with('.') || name.ends_with(' '))
            || name.chars().any(|c| c < ' ' || "<>:\"/\\|?*".contains(c))
        {
            return Err(invalid("unsupported resource component"));
        }
        let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
        let numbered = stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|s| {
                matches!(
                    s,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "Â¹" | "Â²" | "Â³"
                )
            });
        if numbered
            || matches!(
                stem.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            )
        {
            return Err(invalid("resource device name is unsupported"));
        }
    }
    let root = [u16::from(drive), u16::from(b':'), u16::from(b'\\'), 0];
    // SAFETY: root is a NUL-terminated drive-letter path, no borrowed OS handles.
    if !matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 5 | 6) {
        return Err(invalid("resource drive is not local"));
    }
    Ok(())
}

#[cfg(windows)]
fn check_handle(file: &File) -> io::Result<Metadata> {
    use std::os::windows::{fs::MetadataExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::*;
    // SAFETY: File owns this handle throughout the metadata call.
    if unsafe { GetFileType(file.as_raw_handle()) } != FILE_TYPE_DISK {
        return Err(invalid("resource is not a disk file"));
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
        return Err(invalid("reparse/offline/resource recall is unsupported"));
    }
    Ok(metadata)
}
#[cfg(windows)]
fn open(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ};
    let file = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    if !check_handle(&file)?.is_file() {
        return Err(invalid("resource is not a regular file"));
    }
    Ok(file)
}
#[cfg(windows)]
fn pin_ancestors(path: &Path) -> io::Result<Vec<File>> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_SHARE_WRITE,
    };
    let mut result = Vec::new();
    let parent = path
        .parent()
        .ok_or_else(|| invalid("resource has no parent"))?;
    for ancestor in parent.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let file = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(ancestor)?;
        if !check_handle(&file)?.is_dir() {
            return Err(invalid("resource ancestor is not an ordinary directory"));
        }
        result.push(file);
    }
    Ok(result)
}
