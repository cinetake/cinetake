//! Retained Windows custody and exclusive, no-replace journal publication.

use super::{check, invalid};
use serde::{Serialize, de::DeserializeOwned};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

mod platform;

pub(super) fn pins(path: &Path) -> io::Result<Vec<File>> {
    crate::scene_package::store::pin_destination_parent(&path.join("session-owned-child"))
}
pub(super) fn same(file: &File, path: &Path) -> io::Result<()> {
    if same_file::Handle::from_file(file.try_clone()?)? != same_file::Handle::from_path(path)? {
        return Err(invalid("session path identity changed"));
    }
    Ok(())
}
pub(super) fn plain(path: &Path) -> io::Result<File> {
    let before = fs::symlink_metadata(path)?;
    if !before.is_file() || before.file_type().is_symlink() {
        return Err(invalid("session entry is not an ordinary file"));
    }
    let file = platform::plain(path)?;
    same(&file, path)?;
    Ok(file)
}
pub(super) fn lease(path: &Path, initialize: bool) -> io::Result<File> {
    platform::lease(path, initialize)
}
pub(super) fn new_id() -> io::Result<String> {
    platform::new_id()
}

pub(super) fn encoded<T: Serialize>(value: &T) -> io::Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec(value)?;
    bytes.push(b'\n');
    Ok(bytes)
}
pub(super) fn read<T: Serialize + DeserializeOwned>(
    path: &Path,
    max: u64,
    cancel: &AtomicBool,
) -> io::Result<(T, Vec<u8>, File)> {
    check(cancel)?;
    let mut file = plain(path)?;
    if file.metadata()?.len() > max {
        return Err(invalid("session journal file exceeds bound"));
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
            return Err(invalid("session journal grew beyond bound"));
        }
        bytes.extend_from_slice(&buffer[..n]);
    }
    let value: T = serde_json::from_slice(&bytes)?;
    if encoded(&value)? != bytes {
        return Err(invalid("session journal is not canonical immutable JSON"));
    }
    Ok((value, bytes, file))
}

struct Temporary {
    file: File,
    path: PathBuf,
    published: bool,
}
impl Drop for Temporary {
    fn drop(&mut self) {
        if !self.published {
            platform::remove_owned(&self.file, &self.path);
        }
    }
}

pub(super) fn write_new(path: &Path, bytes: &[u8], cancel: &AtomicBool) -> io::Result<()> {
    check(cancel)?;
    let root = path
        .parent()
        .ok_or_else(|| invalid("journal path has no parent"))?;
    let temporary = tempfile::Builder::new()
        .prefix(".ct-take-")
        .disable_cleanup(true)
        .make_in(root, platform::create)?;
    let (file, path_temp) = temporary.into_parts();
    let mut owned = Temporary {
        file,
        path: path_temp.to_path_buf(),
        published: false,
    };
    for chunk in bytes.chunks(64 * 1024) {
        check(cancel)?;
        owned.file.write_all(chunk)?;
    }
    owned.file.sync_all()?;
    check(cancel)?;
    same(&owned.file, &owned.path)?;
    platform::publish(&owned.file, &owned.path, path)?;
    owned.published = true;
    owned.file.sync_all()?;
    Ok(())
}
