//! Explicit durable render storage, independent of projects, history and settings.
//!
//! A receipt is the commit record; its separate immutable journal copy remembers
//! a known key even if both the ordinary receipt and payload are removed. A
//! partial or changed entry is never repaired, replaced or silently rendered
//! again. Removing the whole store/history is an explicit fresh-store boundary.
use super::manifest::{RecordingMetadata, validate_output_metadata};
use std::fs::{self, File};
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

mod files;
mod receipt;
#[cfg(test)]
mod tests;

use files::{OwnedTemp, identity, open_plain, pin_directory};
use receipt::{Receipt, digest, read_receipt};

/// Retain local ordinary destination ancestors while an explicitly confirmed
/// package is streamed and atomically published. This grants no source paths.
pub(super) fn pin_destination_parent(path: &Path) -> io::Result<Vec<File>> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| invalid("absolute package destination required"))?;
    if !path.is_absolute() {
        return Err(invalid("absolute package destination required"));
    }
    pin_directory(parent)
}

/// Publishes a directory this process built under `destination`, which must not
/// exist: nothing is replaced. Both lie in one directory, so it is one rename.
pub(crate) fn publish_directory(source: &Path, destination: &Path) -> io::Result<()> {
    files::publish_directory(source, destination)
}

/// Read custody for the take project's original JSON, without granting any of
/// its referenced resources. The caller retains separate ancestor pins.
pub(crate) fn open_retained_input(path: &Path) -> io::Result<File> {
    files::open_plain(path)
}

const HEADER_NAME: &str = "scene-render-store.json";
const HEADER: &[u8] = b"{\"format\":\"ct-scene-render-store\",\"version\":1}\n";
const MAX_BYTES: u64 = (1 << 53) - 1;

/// Owned streaming staging for the Windows takes publisher. On Windows the
/// retained-handle rename is the final fallible publication operation.
pub(crate) struct PackageTemp(files::OwnedTemp);
impl PackageTemp {
    pub(crate) fn new(parent: &Path) -> io::Result<Self> {
        Ok(Self(files::OwnedTemp::new(parent)?))
    }
    pub(crate) fn file_mut(&mut self) -> &mut File {
        self.0.file_mut()
    }
    pub(crate) fn publish(&mut self, destination: &Path) -> io::Result<()> {
        self.0.publish(destination)
    }
}

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

fn check(cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Acquire) {
        Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "render store cancelled",
        ))
    } else {
        Ok(())
    }
}

struct Root {
    path: PathBuf,
    _pins: Vec<File>,
    _header: File,
}

#[derive(Clone)]
pub(crate) struct Store {
    root: Arc<Root>,
}

/// Retained file custody lasts through review and archive streaming. The file is
/// rewound on return. Callers must not write through this read-only handle.
pub(crate) struct Artifact {
    path: PathBuf,
    file: File,
    receipt: Receipt,
    _receipt: File,
    _journal: File,
    _root: Arc<Root>,
}

impl Artifact {
    /// Duplicated read custody and the store's ancestor pins outlive a Review
    /// surface while its isolated decoder/player is retiring on another thread.
    pub(crate) fn preview_lease(&self) -> io::Result<Box<dyn Send + 'static>> {
        Ok(Box::new((self.file.try_clone()?, Arc::clone(&self._root))))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn file_mut(&mut self) -> &mut File {
        &mut self.file
    }

    pub(crate) fn metadata(&self) -> &RecordingMetadata {
        &self.receipt.output
    }

    pub(crate) fn bytes(&self) -> u64 {
        self.receipt.bytes
    }

    pub(crate) fn sha256(&self) -> [u8; 32] {
        self.receipt.sha256
    }
}

impl Store {
    /// The selected directory must already exist and be empty. No automatic
    /// initialization, recursive creation or adoption of foreign contents.
    pub(crate) fn initialize(path: &Path) -> io::Result<Self> {
        let pins = pin_directory(path)?;
        let root = path.canonicalize()?;
        if fs::read_dir(&root)?.next().transpose()?.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "render store is not empty",
            ));
        }
        let mut header = OwnedTemp::new(&root)?;
        header.file_mut().write_all(HEADER)?;
        header.file_mut().sync_all()?;
        header.publish(&root.join(HEADER_NAME))?;
        drop(header);
        let initialized = Self::open(&root);
        drop(pins);
        initialized
    }

    /// A missing or foreign header is an error, never an implicit reset.
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        let pins = pin_directory(path)?;
        let root = path.canonicalize()?;
        let mut header = open_plain(&root.join(HEADER_NAME))?;
        let mut bytes = Vec::new();
        (&mut header)
            .take((HEADER.len() + 1) as u64)
            .read_to_end(&mut bytes)?;
        if bytes != HEADER {
            return Err(invalid("unrecognized render store"));
        }
        Ok(Self {
            root: Arc::new(Root {
                path: root,
                _pins: pins,
                _header: header,
            }),
        })
    }

    fn paths(&self, key: &[u8; 32]) -> [PathBuf; 3] {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut name = String::with_capacity(64);
        for byte in key {
            name.push(char::from(HEX[usize::from(byte >> 4)]));
            name.push(char::from(HEX[usize::from(byte & 15)]));
        }
        ["mp4", "json", "known.json"].map(|suffix| self.root.path.join(format!("{name}.{suffix}")))
    }

    fn verify_root(&self) -> io::Result<()> {
        let metadata = fs::symlink_metadata(&self.root.path)?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(invalid("render store directory changed"));
        }
        files::same_path(
            self.root._pins.last().expect("retained store directory"),
            &self.root.path,
        )?;
        files::same_path(&self.root._header, &self.root.path.join(HEADER_NAME))
    }

    pub(crate) fn lookup(
        &self,
        key: &[u8; 32],
        cancel: &AtomicBool,
    ) -> io::Result<Option<Artifact>> {
        check(cancel)?;
        self.verify_root()?;
        let paths = self.paths(key);
        let present = paths
            .each_ref()
            .map(|path| match fs::symlink_metadata(path) {
                Ok(_) => Ok(true),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
                Err(error) => Err(error),
            });
        let [payload, receipt, journal] = present;
        let present = [payload?, receipt?, journal?];
        if present == [false; 3] {
            return Ok(None);
        }
        if present != [true; 3] {
            return Err(invalid("known rendered artifact is missing or incomplete"));
        }
        let (receipt_file, receipt, encoded) = read_receipt(&paths[1], key)?;
        let (journal_file, _, journal_bytes) = read_receipt(&paths[2], key)?;
        if encoded != journal_bytes {
            return Err(invalid(
                "render receipt conflicts with its immutable journal",
            ));
        }
        let mut file = open_plain(&paths[0])?;
        if identity(&file)? != receipt.identity || file.metadata()?.len() != receipt.bytes {
            return Err(invalid("stored rendered artifact identity or size changed"));
        }
        if digest(&mut file, receipt.bytes, cancel)? != receipt.sha256 {
            return Err(invalid("stored rendered artifact bytes changed"));
        }
        files::same_path(&file, &paths[0])?;
        file.rewind()?;
        Ok(Some(Artifact {
            path: paths[0].clone(),
            file,
            receipt,
            _receipt: receipt_file,
            _journal: journal_file,
            _root: Arc::clone(&self.root),
        }))
    }

    /// Metadata must describe this completed encoded file's actual presentation
    /// clock. This store checks bytes/identity, not codecs or presentation claims.
    pub(crate) fn publish(
        &self,
        key: &[u8; 32],
        source: &Path,
        output: RecordingMetadata,
        cancel: &AtomicBool,
    ) -> io::Result<Artifact> {
        validate_output_metadata(&output)?;
        check(cancel)?;
        let existing = self.lookup(key, cancel)?;
        let mut input = open_plain(source)?;
        let source_identity = identity(&input)?;
        let bytes = input.metadata()?.len();
        if bytes == 0 || bytes > MAX_BYTES {
            return Err(invalid("rendered output size is outside the store bounds"));
        }
        if let Some(existing) = existing {
            let hash = digest(&mut input, bytes, cancel)?;
            files::same_path(&input, source)?;
            return matching(existing, bytes, hash, &output);
        }
        let mut payload = OwnedTemp::new(&self.root.path)?;
        let hash = receipt::copy_and_digest(&mut input, payload.file_mut(), bytes, cancel)?;
        files::same_path(&input, source)?;
        if identity(&input)? != source_identity || input.metadata()?.len() != bytes {
            return Err(invalid("rendered source changed while storing"));
        }
        payload.file_mut().sync_all()?;
        let receipt = Receipt::new(
            *key,
            bytes,
            hash,
            identity(payload.file_mut())?,
            output.clone(),
        );
        let encoded = receipt.encode()?;
        let mut ordinary = OwnedTemp::new(&self.root.path)?;
        let mut journal = OwnedTemp::new(&self.root.path)?;
        for temporary in [&mut ordinary, &mut journal] {
            temporary.file_mut().write_all(&encoded)?;
            temporary.file_mut().sync_all()?;
        }
        // Another worker may finish while this one copies. Identical content
        // reuses the winner; conflicting or partial state is never replaced.
        if let Some(existing) = self.lookup(key, cancel)? {
            return matching(existing, bytes, hash, &output);
        }
        check(cancel)?;
        let paths = self.paths(key);
        self.verify_root()?;
        if let Err(error) = payload.publish(&paths[0]) {
            if error.kind() == io::ErrorKind::AlreadyExists {
                return self
                    .lookup(key, cancel)?
                    .ok_or_else(|| invalid("render publication collided with unknown state"))
                    .and_then(|existing| matching(existing, bytes, hash, &output));
            }
            return Err(error);
        }
        // Publication has begun: do not roll back or abandon a completed payload
        // because of late cancellation. Finish its durable commit records. On
        // an I/O/collision failure the known partial stays visible and refused.
        journal.publish(&paths[2])?;
        ordinary.publish(&paths[1])?;
        drop((payload, journal, ordinary));
        // Cancellation here leaves the completed artifact reusable on reopen.
        self.lookup(key, cancel)?
            .ok_or_else(|| invalid("render publication disappeared"))
    }
}

fn matching(
    artifact: Artifact,
    bytes: u64,
    hash: [u8; 32],
    output: &RecordingMetadata,
) -> io::Result<Artifact> {
    if artifact.bytes() != bytes || artifact.sha256() != hash || artifact.metadata() != output {
        return Err(invalid(
            "same render fingerprint has conflicting bytes or metadata",
        ));
    }
    Ok(artifact)
}
