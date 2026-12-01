//! Short cross-instance admission and pruning transactions. Never held for decoding.
use super::{CacheConfig, proxy, storage};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"CTBUDG01";
const LOCK: &str = ".ct-budget-v1";

pub(super) struct Guard {
    _file: File,
}

pub(super) fn acquire(config: &CacheConfig) -> io::Result<Guard> {
    fs::create_dir_all(&config.directory)?;
    if !storage::plain_directory(&config.directory) {
        return Err(invalid());
    }
    let path = config.directory.join(LOCK);
    let mut file = match OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(mut file) => {
            file.write_all(MAGIC)?;
            file.sync_all()?;
            file
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            if !plain_file(&path) {
                return Err(invalid());
            }
            OpenOptions::new().read(true).write(true).open(&path)?
        }
        Err(error) => return Err(error),
    };
    file.try_lock().map_err(lock_error)?;
    // File position is eight after creation and zero after reopening.
    use std::io::{Seek, SeekFrom};
    file.seek(SeekFrom::Start(0))?;
    let mut magic = [0; 8];
    file.read_exact(&mut magic)?;
    if &magic != MAGIC || file.metadata()?.len() != 8 {
        return Err(invalid());
    }
    Ok(Guard { _file: file })
}

pub(super) fn lock_error(error: TryLockError) -> io::Error {
    match error {
        TryLockError::WouldBlock => io::Error::new(io::ErrorKind::WouldBlock, "cache is in use"),
        TryLockError::Error(error) => error,
    }
}

pub(super) fn plain_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| {
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if m.file_attributes() & 0x400 != 0 {
                return false;
            }
        }
        m.is_file() && !m.file_type().is_symlink()
    })
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "unrecognized cache lock")
}

pub(super) fn reservation_capacity(config: &CacheConfig, protect: &Path) -> io::Result<u64> {
    let bundles = proxy::inventory(config)?;
    let protected: Vec<_> = bundles
        .iter()
        .filter(|b| b.active())
        .map(|b| b.revision_path(config))
        .collect();
    let retained = bundles
        .iter()
        .filter(|b| b.active())
        .fold(8_u64, |sum, b| sum.saturating_add(b.accounted));
    let retained = storage::owned_assets(config)?
        .iter()
        .filter(|(_, p, _)| p == protect || protected.contains(p))
        .fold(retained, |sum, (_, _, bytes)| sum.saturating_add(*bytes));
    Ok(config.max_bytes.saturating_sub(retained))
}

/// Called while Guard is held. Reservations count their admitted maximum, not
/// their current partially encoded length. Leased bundles remain accounted.
pub(super) fn admit(
    config: &CacheConfig,
    additional: u64,
    protect: Option<&Path>,
) -> io::Result<bool> {
    let mut assets = storage::owned_assets(config)?;
    let mut bundles = proxy::inventory(config)?;
    let mut total = assets
        .iter()
        .fold(8_u64, |sum, (_, _, bytes)| sum.saturating_add(*bytes));
    total = bundles
        .iter()
        .fold(total, |sum, bundle| sum.saturating_add(bundle.accounted));
    let protected: Vec<PathBuf> = bundles
        .iter()
        .filter(|b| b.active())
        .map(|b| b.revision_path(config))
        .collect();
    // Retired/crashed work is reclaimed first; live readers are never unlinked.
    for bundle in &mut bundles {
        if !bundle.active() && (bundle.retired || !bundle.ready) && bundle.remove()? {
            total = total.saturating_sub(bundle.accounted);
            bundle.accounted = 0;
        }
    }
    assets.sort_by_key(|(time, _, _)| *time);
    for (_, path, bytes) in assets {
        if total.saturating_add(additional) <= config.max_bytes {
            break;
        }
        if protect == Some(path.as_path()) || protected.contains(&path) {
            continue;
        }
        match fs::remove_file(path) {
            Ok(()) => total = total.saturating_sub(bytes),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                total = total.saturating_sub(bytes)
            }
            Err(error) => return Err(error),
        }
    }
    bundles.sort_by_key(|bundle| bundle.modified);
    for bundle in &mut bundles {
        if total.saturating_add(additional) <= config.max_bytes {
            break;
        }
        if !bundle.active()
            && bundle.accounted > 0
            && protect != Some(bundle.path.as_path())
            && bundle.remove()?
        {
            total = total.saturating_sub(bundle.accounted);
        }
    }
    if additional == 0 && total > config.max_bytes {
        for bundle in &mut bundles {
            if bundle.active() && bundle.ready {
                bundle.retire()?;
            }
        }
    }
    Ok(total
        .checked_add(additional)
        .is_some_and(|sum| sum <= config.max_bytes))
}
