//! Read-only shotlist-meta-1 admission. No extraction, media parsing or sidecars.
//!
//! The archive stages are the shared reader's; this profile supplies its manifest
//! decision.
use std::{path::Path, sync::atomic::AtomicBool};

use super::{
    manifest::{self, Manifest},
    report::Report,
};
use crate::scene_package::reader::{InventoryFile, archive as shared};

#[cfg(test)]
use sha2::{Digest, Sha256};
#[cfg(test)]
use shared::payload;
pub(super) use shared::{Phase, Progress};

pub(super) type Admitted = shared::Admitted<Manifest>;

impl shared::Admission for Manifest {
    fn files(&self) -> &[InventoryFile] {
        &self.files
    }
    fn report(&self) -> &Report {
        &self.report
    }
}

pub(super) fn read(
    path: &Path,
    cancel: &AtomicBool,
    progress: impl Fn(Progress) + Sync,
) -> Result<Admitted, Report> {
    shared::read(path, cancel, progress, manifest::validate)
}

#[cfg(test)]
use shared::structure;

#[cfg(test)]
mod tests;
