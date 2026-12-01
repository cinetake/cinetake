//! Versioned binary envelopes with a bounded JSON header and raw image/peak bytes.
use super::{Asset, CacheConfig, Key};
use ct_model::Time;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    hash::{Hash, Hasher},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const MAGIC: &[u8; 8] = b"CTCACHE1";
const MAX_HEADER: u64 = 64 * 1024;
pub(super) const MAX_PAYLOAD: u64 = 16 * 1024 * 1024;
const NAMESPACE: &str = "assets-v2";

#[derive(Serialize, Deserialize)]
pub(super) enum Metadata {
    Thumbnail { width: u32, height: u32, pts: Time },
    Waveform { buckets_per_second: u32 },
}
#[derive(Serialize, Deserialize)]
struct Header {
    key: Key,
    metadata: Metadata,
    length: u64,
}

fn filename(key: &Key) -> String {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hash);
    format!("{:016x}.ctcache", hash.finish())
}
pub(super) fn path(config: &CacheConfig, key: &Key) -> PathBuf {
    namespace_directory(&config.directory).join(filename(key))
}

pub(super) fn namespace_directory(directory: &Path) -> PathBuf {
    directory.join(NAMESPACE)
}

pub(super) fn plain_directory(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| {
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                return false;
            }
        }
        metadata.file_type().is_dir() && !metadata.file_type().is_symlink()
    })
}

fn header(path: &Path) -> Option<(File, Header, u64)> {
    let info = fs::symlink_metadata(path).ok()?;
    if !info.file_type().is_file() {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let mut magic = [0; 8];
    file.read_exact(&mut magic).ok()?;
    if &magic != MAGIC {
        return None;
    }
    let mut length = [0; 4];
    file.read_exact(&mut length).ok()?;
    let length = u64::from(u32::from_le_bytes(length));
    if length > MAX_HEADER {
        return None;
    }
    let mut json = vec![0; length as usize];
    file.read_exact(&mut json).ok()?;
    let header: Header = serde_json::from_slice(&json).ok()?;
    if path.file_name()?.to_str()? != filename(&header.key) {
        return None;
    }
    Some((file, header, info.len()))
}

fn valid(header: &Header) -> bool {
    if header.length > MAX_PAYLOAD {
        return false;
    }
    match (&header.metadata, &header.key.asset) {
        (
            Metadata::Thumbnail { width, height, .. },
            Asset::Thumbnail { size, .. } | Asset::RotatedThumbnail { size, .. },
        ) => {
            *width > 0
                && *height > 0
                && *width <= size[0]
                && *height <= size[1]
                && u64::from(*width)
                    .checked_mul(u64::from(*height))
                    .and_then(|pixels| pixels.checked_mul(4))
                    == Some(header.length)
        }
        // Old `Asset::Waveform` records are only recognized for the budget.
        (Metadata::Waveform { buckets_per_second }, Asset::PlacedWaveform { buckets, .. }) => {
            *buckets_per_second > 0 && buckets_per_second == buckets
        }
        _ => false,
    }
}

pub(super) fn read(config: &CacheConfig, key: &Key) -> Option<(Metadata, Vec<u8>)> {
    if !plain_directory(&config.directory.join(NAMESPACE)) {
        return None;
    }
    let (mut file, header, _) = header(&path(config, key))?;
    if &header.key != key || !valid(&header) {
        return None;
    }
    let mut bytes = vec![0; header.length as usize];
    file.read_exact(&mut bytes).ok()?;
    let mut trailing = [0];
    if file.read(&mut trailing).ok()? != 0 {
        return None;
    }
    Some((header.metadata, bytes))
}

pub(super) fn write(
    config: &CacheConfig,
    key: &Key,
    metadata: Metadata,
    bytes: &[u8],
    publish: impl FnOnce(tempfile::NamedTempFile, &Path) -> io::Result<bool>,
) -> io::Result<()> {
    let record = Header {
        key: key.clone(),
        metadata,
        length: bytes.len() as u64,
    };
    if !valid(&record) {
        return Ok(());
    }
    let json = serde_json::to_vec(&record)?;
    let size = 12 + json.len() as u64 + bytes.len() as u64;
    if json.len() as u64 > MAX_HEADER || size > config.max_bytes {
        return Ok(());
    }
    let _budget = super::budget::acquire(config)?;
    let destination = path(config, key);
    let directory = destination.parent().expect("cache namespace");
    fs::create_dir_all(directory)?;
    if !plain_directory(directory) {
        return Ok(());
    }
    // Never overwrite unrelated files, even in the cache namespace.
    if destination.exists() && header(&destination).is_none() {
        return Ok(());
    }
    // Until rename both the old destination and the complete staging file exist.
    // Admit the full staging size while retaining the protected destination.
    if !super::budget::admit(config, size, Some(&destination))? {
        return Ok(());
    }
    let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
    temporary.write_all(MAGIC)?;
    temporary.write_all(&(json.len() as u32).to_le_bytes())?;
    temporary.write_all(&json)?;
    temporary.write_all(bytes)?;
    temporary.flush()?;
    if publish(temporary, &destination)? {
        let _ = super::budget::admit(config, 0, Some(&destination))?;
    }
    Ok(())
}

pub(super) fn owned_assets(
    config: &CacheConfig,
) -> io::Result<Vec<(std::time::SystemTime, PathBuf, u64)>> {
    let mut owned = Vec::new();
    for (directory, legacy) in [
        (namespace_directory(&config.directory), false),
        (config.directory.join("assets-v1"), true),
    ] {
        if !plain_directory(&directory) {
            continue;
        }
        for entry in fs::read_dir(&directory)?.flatten() {
            let path = entry.path();
            let record = if legacy {
                super::legacy::owned(&path)
            } else {
                header(&path)
                    .map(|(file, _, size)| (file, size))
                    .or_else(|| super::revision::owned(&path))
            };
            if let Some((file, size)) = record {
                let modified = file.metadata()?.modified()?;
                drop(file);
                owned.push((modified, path, size));
            }
        }
    }
    Ok(owned)
}

/// Includes proxy reservations and leased bundles in the same cache budget.
pub(super) fn prune(config: &CacheConfig) -> io::Result<()> {
    prune_observed(config, || {})
}

pub(super) fn prune_observed(config: &CacheConfig, locked: impl FnOnce()) -> io::Result<()> {
    let _guard = super::budget::acquire(config)?;
    locked();
    let _ = super::budget::admit(config, 0, None)?;
    Ok(())
}
