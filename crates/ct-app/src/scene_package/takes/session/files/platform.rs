#[cfg(windows)]
use super::invalid;
#[cfg(not(windows))]
use super::same;
use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;

#[cfg(windows)]
use std::os::windows::{
    ffi::OsStrExt,
    fs::{MetadataExt, OpenOptionsExt},
    io::AsRawHandle,
};
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::*;

#[cfg(windows)]
fn ordinary(file: File) -> io::Result<File> {
    let metadata = file.metadata()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the live file handle and initialized output buffer match the API.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if !metadata.is_file()
        || info.nNumberOfLinks != 1
        || metadata.file_attributes()
            & (FILE_ATTRIBUTE_REPARSE_POINT
                | FILE_ATTRIBUTE_DEVICE
                | FILE_ATTRIBUTE_OFFLINE
                | FILE_ATTRIBUTE_RECALL_ON_OPEN
                | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
            != 0
    {
        return Err(invalid(
            "session entry must be an ordinary local single-link file",
        ));
    }
    Ok(file)
}
#[cfg(windows)]
pub(super) fn plain(path: &Path) -> io::Result<File> {
    ordinary(
        OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?,
    )
}
#[cfg(windows)]
pub(super) fn lease(path: &Path, initialize: bool) -> io::Result<File> {
    let file = ordinary(
        OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(initialize)
            .share_mode(0)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?,
    )?;
    if file.metadata()?.len() != 0 {
        return Err(invalid("unrecognized session lease file"));
    }
    file.sync_all()?;
    Ok(file)
}
#[cfg(windows)]
pub(super) fn create(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .create_new(true)
        .read(true)
        .write(true)
        .access_mode(FILE_GENERIC_READ | FILE_GENERIC_WRITE | DELETE)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
}
#[cfg(windows)]
pub(super) fn publish(file: &File, _source: &Path, destination: &Path) -> io::Result<()> {
    let name: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let bytes = (std::mem::offset_of!(FILE_RENAME_INFO, FileName) + name.len() * 2)
        .max(size_of::<FILE_RENAME_INFO>());
    let length = u32::try_from(bytes).map_err(|_| invalid("session path exceeds native bound"))?;
    let mut storage = vec![0usize; bytes.div_ceil(size_of::<usize>())];
    let info = storage.as_mut_ptr().cast::<FILE_RENAME_INFO>();
    // SAFETY: aligned storage includes the terminated absolute UTF-16 name.
    // A file self-handle rename with ReplaceIfExists=false never replaces a winner.
    unsafe {
        (*info).Anonymous.ReplaceIfExists = false;
        (*info).RootDirectory = std::ptr::null_mut();
        (*info).FileNameLength = ((name.len() - 1) * 2) as u32;
        std::ptr::copy_nonoverlapping(
            name.as_ptr(),
            std::ptr::addr_of_mut!((*info).FileName).cast::<u16>(),
            name.len(),
        );
        if SetFileInformationByHandle(file.as_raw_handle(), FileRenameInfo, info.cast(), length)
            == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}
#[cfg(windows)]
pub(super) fn remove_owned(file: &File, _path: &Path) {
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: deletion targets only this exclusively created DELETE-capable file.
    // Failure preserves it; no directory or path-based deletion is attempted.
    unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            (&info as *const FILE_DISPOSITION_INFO).cast(),
            size_of::<FILE_DISPOSITION_INFO>() as u32,
        );
    }
}
#[cfg(windows)]
pub(super) fn new_id() -> io::Result<String> {
    use windows_sys::Win32::Security::Cryptography::{
        BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
    };
    let mut bytes = [0; 16];
    // SAFETY: a fixed writable buffer is filled by the system-preferred RNG.
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status < 0 {
        return Err(io::Error::other(
            "system random session identity unavailable",
        ));
    }
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

// Fail before creating files on platforms without an accepted exclusive custody
// implementation. DTOs and the reducer remain portable; native acceptance is separate.
#[cfg(not(windows))]
pub(super) fn lease(_path: &Path, _initialize: bool) -> io::Result<File> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "guided session custody is currently Windows-only",
    ))
}
#[cfg(not(windows))]
pub(super) fn new_id() -> io::Result<String> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "guided session custody is currently Windows-only",
    ))
}
#[cfg(not(windows))]
pub(super) fn plain(path: &Path) -> io::Result<File> {
    File::open(path)
}
#[cfg(not(windows))]
pub(super) fn create(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(path)
}
#[cfg(not(windows))]
pub(super) fn publish(file: &File, source: &Path, destination: &Path) -> io::Result<()> {
    same(file, source)?;
    std::fs::hard_link(source, destination)?;
    same(file, destination)?;
    remove_owned(file, source);
    Ok(())
}
#[cfg(not(windows))]
pub(super) fn remove_owned(file: &File, path: &Path) {
    if same(file, path).is_ok() {
        let _ = std::fs::remove_file(path);
    }
}
