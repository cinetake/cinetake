//! Directory custody and conservative cleanup across Windows publication.
use super::refused;
use crate::model_fetch::{Failure, Pin};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::os::windows::{
    ffi::OsStrExt,
    fs::{MetadataExt, OpenOptionsExt},
    io::AsRawHandle,
};
use std::path::{Path, PathBuf};
use windows_sys::Win32::Storage::FileSystem::*;

#[derive(PartialEq)]
struct Identity {
    volume: u32,
    index: u64,
    created: u64,
    bytes: u64,
}

impl Identity {
    fn read(file: &File) -> io::Result<Self> {
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the live file handle and initialized output have the SDK types.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let forbidden =
            FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DEVICE;
        if info.dwFileAttributes & forbidden != 0 || info.nNumberOfLinks != 1 {
            return Err(io::Error::other("cap-model-download-stage-error"));
        }
        Ok(Self {
            volume: info.dwVolumeSerialNumber,
            index: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
            created: (u64::from(info.ftCreationTime.dwHighDateTime) << 32)
                | u64::from(info.ftCreationTime.dwLowDateTime),
            bytes: (u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow),
        })
    }
}

struct ClosedFile {
    identity: Identity,
    sha: String,
}

struct OwnedFile {
    name: String,
    open: Option<File>,
    closed: Option<ClosedFile>,
}

pub(super) struct Stage {
    path: PathBuf,
    directory: File,
    files: Vec<OwnedFile>,
    published: bool,
}

impl Stage {
    pub(super) fn new(parent: &Path, prefix: &str) -> Result<Self, Failure> {
        let path = tempfile::Builder::new()
            .prefix(prefix)
            .tempdir_in(parent)?
            .keep();
        // Deny directory replacement until publication or cleanup has finished.
        // If acquiring custody fails, leave the path alone rather than deleting
        // a directory whose identity we did not retain.
        let directory = OpenOptions::new()
            .read(true)
            .access_mode(FILE_READ_ATTRIBUTES | DELETE)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&path)?;
        let metadata = directory.metadata()?;
        if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(refused("cap-model-download-stage-error"));
        }
        Ok(Self {
            path,
            directory,
            files: Vec::new(),
            published: false,
        })
    }

    pub(super) fn create(&mut self, name: &str) -> Result<&mut File, Failure> {
        let file = OpenOptions::new()
            .create_new(true)
            .read(true)
            .write(true)
            .access_mode(FILE_GENERIC_READ | FILE_GENERIC_WRITE | DELETE)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(self.path.join(name))?;
        self.files.push(OwnedFile {
            name: name.into(),
            open: Some(file),
            closed: None,
        });
        Ok(self
            .files
            .last_mut()
            .and_then(|file| file.open.as_mut())
            .expect("created owned model file"))
    }

    pub(super) fn publish(&mut self, destination: &Path, pins: &[Pin]) -> Result<(), Failure> {
        // One more than expected detects an unexpected extra entry.
        let entries = fs::read_dir(&self.path)?
            .take(pins.len() + 1)
            .collect::<io::Result<Vec<_>>>()?;
        if self.files.len() != pins.len()
            || entries.len() != pins.len()
            || entries
                .iter()
                .any(|entry| !pins.iter().any(|pin| entry.file_name() == pin.name))
        {
            return Err(refused("cap-model-download-stage-error"));
        }
        drop(entries);
        let mut identities = Vec::with_capacity(pins.len());
        for (pin, owned) in pins.iter().zip(&self.files) {
            let file = owned.open.as_ref().expect("unpublished owned model file");
            let held = same_file::Handle::from_file(file.try_clone()?)?;
            if owned.name != pin.name
                || held != same_file::Handle::from_path(self.path.join(pin.name))?
            {
                return Err(refused("cap-model-download-stage-error"));
            }
            identities.push(Identity::read(file)?);
        }
        // Windows refuses a directory rename while any child handle remains
        // open, including a metadata-only identity handle. Save conservative
        // cleanup evidence, then close every child before the atomic rename.
        for ((owned, identity), pin) in self.files.iter_mut().zip(identities).zip(pins) {
            owned.closed = Some(ClosedFile {
                identity,
                sha: pin.sha.clone(),
            });
            drop(owned.open.take());
        }
        rename_directory(&self.directory, destination)?;
        self.published = true;
        Ok(())
    }
}

fn rename_directory(directory: &File, destination: &Path) -> io::Result<()> {
    let name: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let name_bytes = (name.len() - 1) * size_of::<u16>();
    let bytes = (std::mem::offset_of!(FILE_RENAME_INFO, FileName) + name.len() * size_of::<u16>())
        .max(size_of::<FILE_RENAME_INFO>());
    let length =
        u32::try_from(bytes).map_err(|_| io::Error::other("cap-model-download-stage-error"))?;
    // Pointer-sized words provide the struct's alignment. Include the explicit
    // NUL in the buffer; FileNameLength counts only the preceding UTF-16 bytes.
    let mut storage = vec![0usize; bytes.div_ceil(size_of::<usize>())];
    let info = storage.as_mut_ptr().cast::<FILE_RENAME_INFO>();
    // SAFETY: storage is aligned and large enough for the fixed header and all
    // UTF-16 code units. RootDirectory stays NULL and ReplaceIfExists false.
    // The retained DELETE-capable directory handle identifies our exact stage.
    unsafe {
        (*info).Anonymous.ReplaceIfExists = false;
        (*info).RootDirectory = std::ptr::null_mut();
        (*info).FileNameLength = name_bytes as u32;
        std::ptr::copy_nonoverlapping(
            name.as_ptr(),
            std::ptr::addr_of_mut!((*info).FileName).cast::<u16>(),
            name.len(),
        );
        if SetFileInformationByHandle(
            directory.as_raw_handle(),
            FileRenameInfo,
            info.cast(),
            length,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

fn delete_owned(file: &File) {
    let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: callers hold DELETE access to the exact object being removed.
    // Errors preserve the object. A nonempty directory cannot be deleted here.
    unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            (&disposition as *const FILE_DISPOSITION_INFO).cast(),
            size_of::<FILE_DISPOSITION_INFO>() as u32,
        );
    }
}

fn reopen_unchanged(path: &Path, closed: &ClosedFile) -> Option<File> {
    // Deny writers while comparing content and deleting through this handle.
    // Never follow a reparse point, and never delete a replacement by pathname.
    let mut file = OpenOptions::new()
        .read(true)
        .access_mode(FILE_GENERIC_READ | DELETE)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()?;
    if Identity::read(&file).ok()? != closed.identity {
        return None;
    }
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).ok()?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    (format!("{:x}", hash.finalize()) == closed.sha).then_some(file)
}

impl Drop for Stage {
    fn drop(&mut self) {
        if self.published {
            return;
        }
        for owned in &self.files {
            if let Some(file) = &owned.open {
                delete_owned(file);
            } else if let Some(closed) = &owned.closed
                && let Some(file) = reopen_unchanged(&self.path.join(&owned.name), closed)
            {
                delete_owned(&file);
            }
        }
        self.files.clear();
        // Never recurse: unexpected/replaced files survive along with the stage.
        delete_owned(&self.directory);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn failed_publication_preserves_same_identity_same_size_modified_content() {
        let parent = tempfile::tempdir().unwrap();
        let destination = parent.path().join("existing");
        fs::create_dir(&destination).unwrap();
        fs::write(destination.join("user.txt"), b"preserve destination").unwrap();
        let body = b"generated literal model";
        let pins = ["model.bin", "vad.bin"].map(|name| Pin {
            name,
            url: String::new(),
            bytes: body.len() as u64,
            sha: format!("{:x}", Sha256::digest(body)),
        });
        let mut stage = Stage::new(parent.path(), ".ct-caption-models-").unwrap();
        for pin in &pins {
            let file = stage.create(pin.name).unwrap();
            file.write_all(body).unwrap();
            file.sync_all().unwrap();
        }
        let path = stage.path.clone();
        assert!(stage.publish(&destination, &pins).is_err());
        assert!(stage.files.iter().all(|owned| owned.open.is_none()));
        let changed = vec![b'x'; body.len()];
        fs::write(path.join(pins[0].name), &changed).unwrap();
        drop(stage);
        assert_eq!(fs::read(path.join(pins[0].name)).unwrap(), changed);
        assert!(!path.join(pins[1].name).exists());
        assert_eq!(fs::read_dir(path).unwrap().count(), 1);
        assert_eq!(
            fs::read(destination.join("user.txt")).unwrap(),
            b"preserve destination"
        );
        assert_eq!(fs::read_dir(destination).unwrap().count(), 1);
    }
}
