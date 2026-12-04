//! Private takes-basic-1 writer. The session ledger owns historical identity and
//! version allocation; this component freezes outgoing declarations and streams
//! only retained rendered artifacts and explicitly supplied licence bytes.
use crate::scene_package::{manifest, store};
use manifest::{FileIdentity, Provenance, RecordingMetadata, Rights};
use sha2::{Digest, Sha256};
use std::{io, path::Path, sync::atomic::AtomicBool};

mod encode;
mod stream;
#[cfg(test)]
mod tests;

pub(crate) const MAX_TAKES: usize = 256;
pub(super) const MAX_LICENSE: usize = 1024 * 1024;
const MAX_LICENSES: usize = 16 * 1024 * 1024;
const MAX_PAYLOAD: u64 = 20 * 1024 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BasedOn {
    pub package_id: String,
    pub project_ref: String,
    pub revision: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Spec {
    pub package_id: String,
    pub created_at: String,
    pub generator_name: String,
    pub generator_version: String,
    pub language: Option<String>,
    pub based_on: BasedOn,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Assignment {
    pub id: String,
    pub shot_id: String,
    /// Captured when recorded, never replaced with the current guide revision.
    pub shot_revision: String,
    pub number: u64,
    pub version: u64,
    pub preferred: bool,
    /// Original capture-start RFC3339 timestamp, not the render/export time.
    pub recorded_at: String,
}

pub(crate) struct Take {
    pub assignment: Assignment,
    pub artifact: store::Artifact,
    pub rights: Rights,
    pub provenance: Provenance,
    /// Literal already-reviewed UTF8 bytes; no implicit file/URL resolver.
    pub license: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Summary {
    pub assignment: Assignment,
    pub metadata: RecordingMetadata,
    pub media: FileIdentity,
    pub content_hash: [u8; 32],
    pub media_id: String,
    pub media_path: String,
    pub license_path: Option<String>,
}

struct Retained {
    artifact: store::Artifact,
    observation: stream::Observation,
}

struct License {
    path: String,
    bytes: Vec<u8>,
    identity: FileIdentity,
}

/// All reviewable inputs are owned and immutable after preparation. Reusing this
/// object for a retry cannot silently change declarations or source versions.
pub(crate) struct Prepared {
    manifest: Vec<u8>,
    summaries: Vec<Summary>,
    artifacts: Vec<Retained>,
    licenses: Vec<License>,
}

impl Prepared {
    pub(crate) fn manifest_bytes(&self) -> &[u8] {
        &self.manifest
    }

    pub(crate) fn summaries(&self) -> &[Summary] {
        &self.summaries
    }

    pub(crate) fn manifest_sha256(&self) -> [u8; 32] {
        Sha256::digest(&self.manifest).into()
    }
}

/// Native output authority belongs to the B1 producer/auditor/store. Preparation
/// validates those retained metadata bounds; it does not infer codecs from bytes.
pub(crate) fn prepare(spec: Spec, takes: Vec<Take>) -> io::Result<Prepared> {
    encode::prepare(spec, takes)
}

/// Basic-profile digest: exactly two ASCII lines, including both final LFs.
/// Assignment, versions, rights and provenance deliberately do not participate.
pub(crate) fn content_hash(media_sha256: [u8; 32]) -> [u8; 32] {
    let mut digest = Sha256::new();
    digest.update(b"scene-package-take-content-v2\nmedia ");
    digest.update(hex(media_sha256).as_bytes());
    digest.update(b"\n");
    digest.finalize().into()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Receipt {
    pub archive_bytes: u64,
    pub archive_sha256: [u8; 32],
    pub manifest_sha256: [u8; 32],
}

#[derive(Debug)]
pub(crate) enum Outcome {
    /// The atomic no-replace rename completed. Later cancellation cannot retract
    /// this fact. The caller must finalize its durable pending ledger entry.
    Published(Receipt),
    /// This invocation did not publish the destination. Existing destinations,
    /// including a competing winner, are left untouched.
    NotPublished(io::Error),
}

pub(crate) fn publish(destination: &Path, prepared: &mut Prepared, cancel: &AtomicBool) -> Outcome {
    match stream::publish(destination, prepared, cancel) {
        Ok(receipt) => Outcome::Published(receipt),
        Err(error) => Outcome::NotPublished(error),
    }
}

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, reason)
}

fn hex(value: [u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut result = String::with_capacity(64);
    for byte in value {
        result.push(HEX[usize::from(byte >> 4)] as char);
        result.push(HEX[usize::from(byte & 15)] as char);
    }
    result
}
