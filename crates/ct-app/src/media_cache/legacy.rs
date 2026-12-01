//! Recognition only: old assets count toward eviction, but are never fresh reads.
use super::{Asset, storage};
use serde::Deserialize;
use std::{
    fs::{self, File},
    hash::{Hash, Hasher},
    io::Read,
    path::Path,
};

#[derive(Deserialize, Hash)]
struct Key {
    source: std::path::PathBuf,
    bytes: u64,
    modified_ns: u128,
    asset: Asset,
}

#[derive(Deserialize)]
struct Header {
    key: Key,
    #[serde(rename = "metadata")]
    _metadata: storage::Metadata,
    length: u64,
}

pub(super) fn owned(path: &Path) -> Option<(File, u64)> {
    let info = fs::symlink_metadata(path).ok()?;
    if !info.file_type().is_file() || info.file_type().is_symlink() {
        return None;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if info.file_attributes() & 0x400 != 0 {
            return None;
        }
    }
    let mut file = File::open(path).ok()?;
    let mut prefix = [0; 12];
    file.read_exact(&mut prefix).ok()?;
    if &prefix[..8] != b"CTCACHE1" {
        return None;
    }
    let length = u64::from(u32::from_le_bytes(prefix[8..].try_into().ok()?));
    if length > 64 * 1024 {
        return None;
    }
    let mut json = vec![0; length as usize];
    file.read_exact(&mut json).ok()?;
    let header: Header = serde_json::from_slice(&json).ok()?;
    if header.length > storage::MAX_PAYLOAD || info.len() != 12 + length + header.length {
        return None;
    }
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    header.key.hash(&mut hash);
    let expected = format!("{:016x}.ctcache", hash.finish());
    if path.file_name().and_then(|name| name.to_str()) != Some(expected.as_str()) {
        return None;
    }
    Some((file, info.len()))
}
