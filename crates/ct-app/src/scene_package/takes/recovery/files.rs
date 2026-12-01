//! Ordinary local files, bounded canonical receipts and retained source identity.
use super::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{
    fs::OpenOptions,
    io::{Read, Seek, Write},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Identity {
    volume: [u8; 8],
    object: [u8; 16],
    created: [u8; 8],
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    pub path: PathBuf,
    identity: Identity,
    bytes: u64,
    sha256: [u8; 32],
}
pub(super) struct Pinned {
    file: File,
    record: Record,
    _directories: Vec<File>,
}
impl Pinned {
    pub(super) fn open(path: &Path, cancel: &AtomicBool) -> io::Result<Self> {
        let directories = crate::scene_package::store::pin_destination_parent(path)?;
        let mut file = managed_source(path)?;
        let bytes = file.metadata()?.len();
        if bytes == 0 || bytes > MAX_RESOURCE {
            return Err(invalid("recovery resource size outside admitted bound"));
        }
        let record = Record {
            path: path.into(),
            identity: identity(&file)?,
            bytes,
            sha256: hash(&mut file, bytes, cancel)?,
        };
        let result = Self {
            file,
            record,
            _directories: directories,
        };
        result.validate_name()?;
        Ok(result)
    }
    pub(super) fn record(&self) -> Record {
        self.record.clone()
    }
    pub(super) fn verify(&mut self, cancel: &AtomicBool) -> io::Result<()> {
        self.validate_name()?;
        if identity(&self.file)? != self.record.identity
            || hash(&mut self.file, self.record.bytes, cancel)? != self.record.sha256
        {
            return Err(invalid("recovered recording identity or bytes changed"));
        }
        self.validate_name()
    }
    pub(super) fn validate_name(&self) -> io::Result<()> {
        same(&self.file, &self.record.path)
    }
}
fn hash(file: &mut File, bytes: u64, cancel: &AtomicBool) -> io::Result<[u8; 32]> {
    file.rewind()?;
    let mut hash = Sha256::new();
    let mut total = 0u64;
    let mut buffer = [0; 64 * 1024];
    loop {
        check(cancel)?;
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        total = total
            .checked_add(n as u64)
            .ok_or_else(|| invalid("recovery resource size overflow"))?;
        if total > bytes {
            return Err(invalid("recovery resource grew"));
        }
        hash.update(&buffer[..n]);
    }
    if total != bytes || file.metadata()?.len() != bytes {
        return Err(invalid("recovery resource size changed"));
    }
    Ok(hash.finalize().into())
}

pub(super) fn same(file: &File, path: &Path) -> io::Result<()> {
    if same_file::Handle::from_file(file.try_clone()?)? != same_file::Handle::from_path(path)? {
        return Err(invalid("recovery file identity changed"));
    }
    Ok(())
}
pub(super) fn bounded(file: &mut File, max: u64, cancel: &AtomicBool) -> io::Result<Vec<u8>> {
    if file.metadata()?.len() > max {
        return Err(invalid("recovery file exceeds size bound"));
    }
    let mut bytes = Vec::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        check(cancel)?;
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        if bytes.len() as u64 + n as u64 > max {
            return Err(invalid("recovery file grew beyond bound"));
        }
        bytes.extend_from_slice(&buffer[..n]);
    }
    Ok(bytes)
}
fn encoded<T: Serialize>(value: &T) -> io::Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec(value)?;
    bytes.push(b'\n');
    if bytes.len() as u64 > MAX_RECEIPT {
        return Err(invalid("recovery receipt exceeds size bound"));
    }
    Ok(bytes)
}
pub(super) fn read<T: DeserializeOwned + Serialize>(
    path: &Path,
    cancel: &AtomicBool,
) -> io::Result<(T, File)> {
    let mut file = plain(path)?;
    let bytes = bounded(&mut file, MAX_RECEIPT, cancel)?;
    let value = serde_json::from_slice(&bytes)?;
    if encoded(&value)? != bytes {
        return Err(invalid("recovery receipt is not canonical immutable JSON"));
    }
    Ok((value, file))
}
pub(super) fn retain_or_write<T: DeserializeOwned + Serialize + PartialEq>(
    path: &Path,
    value: &T,
    cancel: &AtomicBool,
) -> io::Result<File> {
    match read::<T>(path, cancel) {
        Ok((existing, file)) if existing == *value => return Ok(file),
        Ok(_) => return Err(invalid("recovery receipt conflicts with prior evidence")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let bytes = encoded(value)?;
    check(cancel)?;
    // Never overwrite, roll back, or delete a partial/unknown receipt. A crash
    // while writing leaves an explicit refusal, never false completed evidence.
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    drop(file);
    let (saved, file) = read::<T>(path, cancel)?;
    if saved != *value {
        return Err(invalid("recovery receipt changed after creation"));
    }
    Ok(file)
}

#[cfg(windows)]
pub(super) fn plain(path: &Path) -> io::Result<File> {
    open(path, false)
}
#[cfg(windows)]
fn managed_source(path: &Path) -> io::Result<File> {
    open(path, true)
}
#[cfg(windows)]
fn open(path: &Path, managed: bool) -> io::Result<File> {
    use std::os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    };
    use windows_sys::Win32::Storage::FileSystem::*;
    let file = OpenOptions::new()
        .read(true)
        // The recorder publishes by hard-linking its owned private source. Its
        // acknowledgement may remove that private link while we retain the same
        // file object's bytes. Names must be checked again before adoption.
        .share_mode(FILE_SHARE_READ | if managed { FILE_SHARE_DELETE } else { 0 })
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let meta = file.metadata()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: live file and initialized native output buffer.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if !meta.is_file()
        || !(1..=if managed { 2 } else { 1 }).contains(&info.nNumberOfLinks)
        || meta.file_attributes()
            & (FILE_ATTRIBUTE_REPARSE_POINT
                | FILE_ATTRIBUTE_DEVICE
                | FILE_ATTRIBUTE_OFFLINE
                | FILE_ATTRIBUTE_RECALL_ON_OPEN
                | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
            != 0
    {
        return Err(invalid(
            "recovery requires an ordinary local file with the admitted link count",
        ));
    }
    same(&file, path)?;
    Ok(file)
}
#[cfg(windows)]
fn identity(file: &File) -> io::Result<Identity> {
    use std::os::windows::{fs::MetadataExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::*;
    let mut native = FILE_ID_INFO::default();
    // SAFETY: correctly sized initialized native identity output buffer.
    if unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileIdInfo,
            (&mut native as *mut FILE_ID_INFO).cast(),
            size_of::<FILE_ID_INFO>() as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(Identity {
        volume: native.VolumeSerialNumber.to_le_bytes(),
        object: native.FileId.Identifier,
        created: file.metadata()?.creation_time().to_le_bytes(),
    })
}
#[cfg(not(windows))]
pub(super) fn plain(_: &Path) -> io::Result<File> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "guided recovery custody is currently Windows-only",
    ))
}
#[cfg(not(windows))]
fn managed_source(path: &Path) -> io::Result<File> {
    plain(path)
}
#[cfg(not(windows))]
fn identity(_: &File) -> io::Result<Identity> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}
