//! Read-only `project-cut-1` admission of a `.scenepkg`. No extraction and no media
//! parsing: every listed file is hashed, none is opened as a medium.
//!
//! The archive stages are the shared reader's; this profile supplies its manifest
//! decision. A manifest the reader refuses, a required feature included, ends the
//! admission before the inventory or any payload is read (spec 13.1).
use std::{path::Path, sync::atomic::AtomicBool};

use super::manifest::{self, Manifest};
use crate::scene_package::reader::{
    InventoryFile,
    archive::{self as shared, Progress},
    report::Report,
};

#[cfg(test)]
mod tests;

/// An admitted package. It keeps the archive open and pinned, so the bytes that
/// were checked are the bytes a later step reads.
pub type Admitted = shared::Admitted<Manifest>;

impl shared::Admission for Manifest {
    fn files(&self) -> &[InventoryFile] {
        &self.files
    }
    fn report(&self) -> &Report {
        &self.report
    }
}

/// Admits the package at `path`: directory, manifest, the reader's decision,
/// inventory sizes, then the SHA-256 of every entry. `cancel` ends it with the
/// code `CANCELLED`.
pub fn read(
    path: &Path,
    cancel: &AtomicBool,
    progress: impl Fn(Progress) + Sync,
) -> Result<Admitted, Report> {
    shared::read(path, cancel, progress, manifest::validate)
}
