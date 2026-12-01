use super::{MAX_BYTES, check, files, invalid};
use crate::scene_package::manifest::{RecordingMetadata, validate_output_metadata};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::AtomicBool;

const LIMIT: usize = 32 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Receipt {
    format: String,
    version: u8,
    fingerprint: [u8; 32],
    pub bytes: u64,
    pub sha256: [u8; 32],
    pub identity: files::Identity,
    pub output: RecordingMetadata,
}

impl Receipt {
    pub fn new(
        fingerprint: [u8; 32],
        bytes: u64,
        sha256: [u8; 32],
        identity: files::Identity,
        output: RecordingMetadata,
    ) -> Self {
        Self {
            format: "ct-scene-render-artifact".into(),
            version: 1,
            fingerprint,
            bytes,
            sha256,
            identity,
            output,
        }
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let bytes = serde_json::to_vec(self).map_err(|_| invalid("invalid render receipt"))?;
        if bytes.len() > LIMIT {
            return Err(invalid("render receipt exceeds its byte bound"));
        }
        Ok(bytes)
    }
}

pub(super) fn read_receipt(path: &Path, key: &[u8; 32]) -> io::Result<(File, Receipt, Vec<u8>)> {
    let mut file = files::open_plain(path)?;
    let mut encoded = Vec::new();
    (&mut file)
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut encoded)?;
    if encoded.len() > LIMIT {
        return Err(invalid("render receipt exceeds its byte bound"));
    }
    let receipt: Receipt =
        serde_json::from_slice(&encoded).map_err(|_| invalid("invalid render receipt"))?;
    if receipt.format != "ct-scene-render-artifact"
        || receipt.version != 1
        || &receipt.fingerprint != key
        || receipt.bytes == 0
        || receipt.bytes > MAX_BYTES
        || receipt.encode()? != encoded
    {
        return Err(invalid("unrecognized or noncanonical render receipt"));
    }
    validate_output_metadata(&receipt.output)?;
    files::same_path(&file, path)?;
    Ok((file, receipt, encoded))
}

pub(super) fn digest(input: &mut File, bytes: u64, cancel: &AtomicBool) -> io::Result<[u8; 32]> {
    copy_and_digest(input, &mut io::sink(), bytes, cancel)
}

pub(super) fn copy_and_digest(
    input: &mut File,
    output: &mut impl Write,
    bytes: u64,
    cancel: &AtomicBool,
) -> io::Result<[u8; 32]> {
    let mut hasher = Sha256::new();
    let mut read = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        check(cancel)?;
        let bound = (bytes - read + 1).min(buffer.len() as u64) as usize;
        let count = input.read(&mut buffer[..bound])?;
        if count == 0 {
            break;
        }
        read += count as u64;
        if read > bytes {
            return Err(invalid("rendered file grew while reading"));
        }
        output.write_all(&buffer[..count])?;
        hasher.update(&buffer[..count]);
    }
    if read != bytes {
        return Err(invalid("rendered file became shorter while reading"));
    }
    check(cancel)?;
    Ok(hasher.finalize().into())
}
