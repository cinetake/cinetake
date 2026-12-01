//! Read-only archive admission shared by the reader profiles: directory, manifest,
//! refusal before any payload, inventory sizes, then the digest of every entry.
//! No extraction, media parsing or sidecars.
use std::{
    collections::BTreeMap,
    io::{Read, Seek, SeekFrom},
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use super::{
    InventoryFile, json,
    report::{Issue, Report},
};
use sha2::{Digest, Sha256};

pub mod payload;
mod pinned;
pub mod structure;

const MAX_MANIFEST: u64 = 16 * 1024 * 1024;
const MAX_TOTAL: u64 = 20 * 1024 * 1024 * 1024;
const MAX_SAFE: u64 = (1 << 53) - 1;
type Result<T> = std::result::Result<T, Report>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Directory,
    Manifest,
    Payload,
    Verify,
}

#[derive(Clone, Copy, Debug)]
pub struct Progress {
    pub phase: Phase,
    pub files_done: u32,
    pub files_total: u32,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

/// What the archive stages need from the manifest a reader admitted.
pub trait Admission {
    fn files(&self) -> &[InventoryFile];
    fn report(&self) -> &Report;
}

pub struct Admitted<M> {
    pub manifest: M,
    custody: Mutex<pinned::Pinned>,
    digest: [u8; 32],
    entries: Vec<structure::Entry>,
}

impl<M: Admission> Admitted<M> {
    /// Reads one listed file again from the pinned archive, in order, for a caller
    /// that stages it. The bytes are those admission hashed: the archive's identity
    /// is rechecked before, and size, CRC-32 and SHA-256 are compared with the
    /// admitted inventory after the last byte. `accept` may stop the transfer with
    /// its own error, which is returned as IO-010.
    pub fn read_listed(
        &self,
        listed: &InventoryFile,
        cancel: &AtomicBool,
        mut accept: impl FnMut(&[u8]) -> std::io::Result<()>,
    ) -> Result<()> {
        check_cancel(cancel)?;
        let entry = self
            .entries
            .iter()
            .find(|entry| !entry.directory && entry.name == listed.path)
            .ok_or_else(|| failure("ZIP-071", &listed.path, "Inventory file is absent"))?;
        let mut pin = self
            .custody
            .lock()
            .map_err(|_| failure("IO-001", "", "Archive custody lock failed"))?;
        pin.check()?;
        let mut hash = Sha256::new();
        let mut refused = None;
        payload::consume(&mut pin.file, entry, cancel, |part| {
            hash.update(part);
            if refused.is_none() {
                refused = accept(part).err();
            }
        })?;
        if let Some(error) = refused {
            return Err(failure(
                "IO-010",
                &listed.path,
                &format!("Cannot write the staged file: {error}"),
            ));
        }
        let digest: [u8; 32] = hash.finalize().into();
        require(
            entry.size == listed.bytes && digest == listed.sha256,
            "ZIP-073",
            &listed.path,
            "Staged bytes differ from the admitted inventory",
        )
    }
}

impl<M> Admitted<M> {
    /// Rehash the exact retained handle and recheck both its identity and names.
    /// This does not reparse media or create any files.
    pub fn verify(&self, cancel: &AtomicBool) -> Result<()> {
        check_cancel(cancel)?;
        let mut pin = self
            .custody
            .lock()
            .map_err(|_| failure("IO-001", "", "Archive custody lock failed"))?;
        pin.check()?;
        let current = hash_archive(&mut pin, cancel, &|_| {})?;
        require(
            current == self.digest,
            "IO-002",
            "",
            "The selected archive changed after admission",
        )?;
        pin.check()
    }
}

/// What every admission reads first: the directory, and the bytes of the manifest
/// with what its payload proved about them.
struct Opening {
    entries: Vec<structure::Entry>,
    /// The manifest among `entries`.
    item: usize,
    bytes: Vec<u8>,
    evidence: Result<payload::Evidence>,
}

fn opening(
    pin: &mut pinned::Pinned,
    cancel: &AtomicBool,
    progress: &impl Fn(Progress),
) -> Result<Opening> {
    progress(Progress {
        phase: Phase::Directory,
        files_done: 0,
        files_total: 0,
        bytes_done: 0,
        bytes_total: pin.len(),
    });
    let entries = structure::read(&mut pin.file, pin.observed_len, cancel)?;
    let item = entries
        .iter()
        .position(|e| e.name == "manifest.json")
        .ok_or_else(|| failure("ZIP-063", "", "Exactly one root manifest.json is required"))?;
    progress(Progress {
        phase: Phase::Manifest,
        files_done: 0,
        files_total: entries.len() as u32,
        bytes_done: 0,
        bytes_total: entries[item].size,
    });
    let mut bytes = Vec::with_capacity(entries[item].size.min(MAX_MANIFEST) as usize);
    // CRC/size failures are retained until the strict manifest decision. Other
    // kinds/invalid manifests must not reach inventory or payload admission.
    let evidence = payload::decode(&mut pin.file, &entries[item], cancel, |part| {
        bytes.extend_from_slice(part)
    });
    check_cancel(cancel)?;
    if let Err(report) = &evidence
        && report
            .issues
            .iter()
            .any(|i| !matches!(i.code.as_str(), "ZIP-064" | "ZIP-065" | "ZIP-066"))
    {
        return Err(report.clone());
    }
    Ok(Opening {
        entries,
        item,
        bytes,
        evidence,
    })
}

/// The manifest of the archive at `path` as strict JSON, read by the stages every
/// admission starts with: the pinned file, its central directory and local headers,
/// and the manifest's payload with its size and CRC-32. For a caller that has to
/// know what a package says it is before a reader admits it; nothing is decided
/// about the manifest here, and no other payload is read.
pub fn manifest(path: &Path, cancel: &AtomicBool) -> Result<json::Parsed> {
    check_cancel(cancel)?;
    let mut pin = pinned::Pinned::open(path)?;
    let opening = opening(&mut pin, cancel, &|_| {})?;
    opening.evidence?.verify(&opening.entries[opening.item])?;
    json::parse(&opening.bytes).map_err(Report::blocked)
}

/// Admits the archive at `path`. `validate` is the reader's manifest decision; a
/// manifest it refuses ends the admission before the inventory or any payload.
pub fn read<M: Admission>(
    path: &Path,
    cancel: &AtomicBool,
    progress: impl Fn(Progress) + Sync,
    validate: impl FnOnce(&[u8]) -> Result<M>,
) -> Result<Admitted<M>> {
    check_cancel(cancel)?;
    let mut pin = pinned::Pinned::open(path)?;
    let Opening {
        entries,
        item,
        bytes,
        evidence,
    } = opening(&mut pin, cancel, &progress)?;
    let item = &entries[item];
    let manifest = validate(&bytes)?;
    // The size and CRC-32 of the manifest are compared after the strict manifest
    // decision: other kinds and invalid manifests are refused for what they are.
    evidence
        .and_then(|evidence| evidence.verify(item))
        .map_err(|r| with_prior(manifest.report(), r))?;

    let inventory: BTreeMap<_, _> = manifest
        .files()
        .iter()
        .map(|f| (f.path.as_str(), f))
        .collect();
    for entry in entries
        .iter()
        .filter(|e| !e.directory && e.name != "manifest.json")
    {
        require(
            inventory.contains_key(entry.name.as_str()),
            "ZIP-070",
            &entry.name,
            "File is absent from the manifest inventory",
        )
        .map_err(|r| with_prior(manifest.report(), r))?;
    }
    let by_name: BTreeMap<_, _> = entries.iter().map(|e| (e.name.as_str(), e)).collect();
    for listed in manifest.files() {
        let entry = by_name
            .get(listed.path.as_str())
            .filter(|e| !e.directory)
            .ok_or_else(|| {
                with_prior(
                    manifest.report(),
                    failure(
                        "ZIP-071",
                        &listed.path,
                        "Inventory file is absent from the archive",
                    ),
                )
            })?;
        require(
            entry.size == listed.bytes,
            "ZIP-072",
            &listed.path,
            "Inventory size differs from archive size",
        )
        .map_err(|r| with_prior(manifest.report(), r))?;
    }
    let total = entries.iter().map(|e| e.size).sum();
    let mut done = 0u64;
    for (index, entry) in entries.iter().enumerate() {
        check_cancel(cancel)?;
        progress(Progress {
            phase: Phase::Payload,
            files_done: index as u32,
            files_total: entries.len() as u32,
            bytes_done: done,
            bytes_total: total,
        });
        let mut hash = Sha256::new();
        payload::consume(&mut pin.file, entry, cancel, |part| {
            hash.update(part);
            done += part.len() as u64;
            progress(Progress {
                phase: Phase::Payload,
                files_done: index as u32,
                files_total: entries.len() as u32,
                bytes_done: done,
                bytes_total: total,
            });
        })
        .map_err(|r| with_prior(manifest.report(), r))?;
        if let Some(listed) = inventory.get(entry.name.as_str()) {
            let actual: [u8; 32] = hash.finalize().into();
            require(
                actual == listed.sha256,
                "ZIP-073",
                &entry.name,
                "Inventory SHA256 does not match file bytes",
            )
            .map_err(|r| with_prior(manifest.report(), r))?;
        }
    }
    pin.check()?;
    let digest = hash_archive(&mut pin, cancel, &progress)?;
    pin.check()?;
    progress(Progress {
        phase: Phase::Verify,
        files_done: entries.len() as u32,
        files_total: entries.len() as u32,
        bytes_done: pin.len(),
        bytes_total: pin.len(),
    });
    Ok(Admitted {
        manifest,
        custody: Mutex::new(pin),
        digest,
        entries,
    })
}

fn hash_archive(
    pin: &mut pinned::Pinned,
    cancel: &AtomicBool,
    progress: &impl Fn(Progress),
) -> Result<[u8; 32]> {
    pin.file.seek(SeekFrom::Start(0)).map_err(io_error)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut count = 0u64;
    loop {
        check_cancel(cancel)?;
        let n = pin.file.read(&mut buffer).map_err(io_error)?;
        if n == 0 {
            break;
        }
        count = count
            .checked_add(n as u64)
            .ok_or_else(|| failure("IO-002", "", "Archive size overflow"))?;
        require(
            count <= pin.len(),
            "IO-002",
            "",
            "Archive grew during verification",
        )?;
        hasher.update(&buffer[..n]);
        progress(Progress {
            phase: Phase::Verify,
            files_done: 0,
            files_total: 0,
            bytes_done: count,
            bytes_total: pin.len(),
        });
    }
    require(
        count == pin.len(),
        "IO-002",
        "",
        "Archive size changed during verification",
    )?;
    Ok(hasher.finalize().into())
}

fn failure(code: &str, pointer: &str, message: &str) -> Report {
    Report::blocked(Issue::error(code, pointer, message))
}
fn require(ok: bool, code: &str, pointer: &str, message: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(failure(code, pointer, message))
    }
}
fn with_prior(prior: &Report, failure: Report) -> Report {
    let mut report = prior.clone();
    for issue in failure.issues {
        report.push(issue);
    }
    report
}
fn io_error(error: std::io::Error) -> Report {
    failure(
        "IO-001",
        "",
        &format!("Cannot read selected archive: {error}"),
    )
}
fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Acquire) {
        Err(Report::blocked(Issue::refusal(
            "CANCELLED",
            "",
            "Archive review cancelled",
        )))
    } else {
        Ok(())
    }
}
