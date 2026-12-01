//! Small persistent source identities. All calls run on media/cache workers.
use super::{CacheConfig, storage};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    hash::{Hash, Hasher},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const MAGIC: &[u8; 8] = b"CTREV001";
const MAX_HEADER: u64 = 64 * 1024;
const TOKEN_LENGTH: usize = 24;
const PREFIX: &str = ".revision-";

#[derive(Serialize, Deserialize)]
struct Record {
    source: PathBuf,
    token: String,
}

pub(super) fn path(config: &CacheConfig, source: &Path) -> PathBuf {
    storage::namespace_directory(&config.directory).join(filename(source))
}

fn filename(source: &Path) -> String {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hash);
    format!("{:016x}.ctrevision", hash.finish())
}

fn invalid() -> io::Error {
    io::Error::other("unrecognized media source revision")
}

fn read_file(path: &Path) -> io::Result<(File, Record, u64)> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_file() || metadata.file_type().is_symlink() {
        return Err(invalid());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err(invalid());
        }
    }
    let mut file = File::open(path)?;
    let mut magic = [0; 8];
    file.read_exact(&mut magic)?;
    if &magic != MAGIC {
        return Err(invalid());
    }
    let mut length = [0; 4];
    file.read_exact(&mut length)?;
    let length = u64::from(u32::from_le_bytes(length));
    if length > MAX_HEADER || metadata.len() != 12 + length {
        return Err(invalid());
    }
    let mut json = vec![0; length as usize];
    file.read_exact(&mut json)?;
    let record: Record = serde_json::from_slice(&json).map_err(|_| invalid())?;
    let expected = filename(&record.source);
    if record.token.len() != TOKEN_LENGTH
        || !record.token.bytes().all(|b| b.is_ascii_alphanumeric())
        || path.file_name().and_then(|name| name.to_str()) != Some(expected.as_str())
    {
        return Err(invalid());
    }
    Ok((file, record, metadata.len()))
}

pub(super) fn owned(path: &Path) -> Option<(File, u64)> {
    let (file, _, bytes) = read_file(path).ok()?;
    Some((file, bytes))
}

pub(super) fn current(config: &CacheConfig, source: &Path) -> io::Result<Option<String>> {
    let directory = storage::namespace_directory(&config.directory);
    match fs::symlink_metadata(&directory) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
        Ok(_) if !storage::plain_directory(&directory) => return Err(invalid()),
        Ok(_) => {}
    }
    match read_file(&path(config, source)) {
        Ok((_, record, _)) if record.source == source => Ok(Some(record.token)),
        Ok(_) => Err(invalid()), // A hashed filename is not proof of source identity.
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Missing metadata always creates a new identity. Never revive a legacy token.
pub(super) fn prepare(
    config: &CacheConfig,
    source: &Path,
    rotate: bool,
    valid: &dyn Fn() -> bool,
    before_create: impl FnOnce(),
) -> io::Result<(String, bool)> {
    let check = || {
        if valid() {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "stale cache preparation",
            ))
        }
    };
    check()?;
    let previous = current(config, source)?;
    if !rotate && let Some(token) = &previous {
        return Ok((token.clone(), false));
    }
    if previous.is_none() {
        before_create();
    }
    let _budget = super::budget::acquire(config)?;
    check()?;
    if !rotate && let Some(token) = current(config, source)? {
        return Ok((token, false));
    }
    let directory = storage::namespace_directory(&config.directory);
    fs::create_dir_all(&directory)?;
    if !storage::plain_directory(&directory) {
        return Err(invalid());
    }
    // Randomized cache identity, not a cryptographic/security token. create_new
    // also prevents collision with a simultaneously prepared temporary file.
    let mut temporary = tempfile::Builder::new()
        .prefix(PREFIX)
        .rand_bytes(TOKEN_LENGTH)
        .tempfile_in(&directory)?;
    let token = temporary
        .path()
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix(PREFIX))
        .ok_or_else(invalid)?
        .to_owned();
    let json = serde_json::to_vec(&Record {
        source: source.to_owned(),
        token: token.clone(),
    })
    .map_err(|_| invalid())?;
    if json.len() as u64 > MAX_HEADER || 12 + json.len() as u64 > config.max_bytes {
        return Err(io::Error::other("media cache revision exceeds byte budget"));
    }
    let destination = path(config, source);
    // The old revision remains until atomic replacement; account both copies
    // while this complete new envelope is staged under the budget lock.
    check()?;
    if !super::budget::admit(config, 12 + json.len() as u64, Some(&destination))? {
        return Err(io::Error::other("media cache budget is reserved"));
    }
    temporary.write_all(MAGIC)?;
    temporary.write_all(&(json.len() as u32).to_le_bytes())?;
    temporary.write_all(&json)?;
    temporary.flush()?;
    check()?;
    if rotate && current(config, source)?.is_some() {
        // The full source identity was checked, not just the filename hash.
        temporary
            .persist(&destination)
            .map_err(|error| error.error)?;
        Ok((token, true))
    } else {
        match temporary.persist_noclobber(&destination) {
            Ok(_) => Ok((token, true)),
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
                let winner = current(config, source)?.ok_or_else(invalid)?;
                if rotate {
                    // A competing ordinary creator is not this explicit refresh.
                    // Its payload may already be old; publish our own fresh token.
                    error
                        .file
                        .persist(&destination)
                        .map_err(|error| error.error)?;
                    Ok((token, true))
                } else {
                    Ok((winner, false))
                }
            }
            Err(error) => Err(error.error),
        }
    }
}
