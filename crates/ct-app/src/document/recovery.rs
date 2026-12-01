//! Adopt recovery data without removing its only durable copy.

use super::{Document, Project, ProjectError, autosave_dir};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

pub(super) fn at_reserved_name(path: &Path, reserved: &Path) -> std::io::Result<bool> {
    let (Some(name), Some(expected)) = (path.file_name(), reserved.file_name()) else {
        return Ok(false);
    };
    if name.as_encoded_bytes().is_ascii()
        && expected.as_encoded_bytes().is_ascii()
        && !name.eq_ignore_ascii_case(expected)
    {
        return Ok(false);
    }
    let path = std::path::absolute(path)?;
    let reserved = std::path::absolute(reserved)?;
    let (Some(parent), Some(directory)) = (path.parent(), reserved.parent()) else {
        return Ok(false);
    };
    // A fresh document's reserved directory need not exist yet. If the names
    // might match, the actual per-name slot comparison in save_as is decisive.
    Ok(parent == directory
        || (directory.try_exists()? && same_file::is_same_file(parent, directory)?))
}

pub(super) fn fresh_checkpoint_path(project_path: Option<&Path>) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let serial = NEXT.fetch_add(1, Ordering::Relaxed);
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let stem = project_path
        .and_then(Path::file_stem)
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "untitled".into());
    let suffix = format!(
        "-{stamp}-{}-{serial}.{}",
        std::process::id(),
        ct_brand::PROJECT_EXT
    );
    // The same component names the checkpoint file and its ownership directory.
    // Keep all identity fields; only shorten the display stem, at a UTF-8 boundary.
    let mut end = stem.len().min(255 - suffix.len());
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    autosave_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join(format!("{}{suffix}", &stem[..end]))
}

fn claim(
    path: &Path,
    offered: Option<&same_file::Handle>,
) -> Result<super::lease::Lease, ProjectError> {
    let lease = super::lease::Lease::acquire(path)?;
    if let Some(expected) = offered
        && &same_file::Handle::from_path(path)? != expected
    {
        return Err(
            std::io::Error::other("project checkpoint changed since it was offered").into(),
        );
    }
    Ok(lease)
}

impl Document {
    /// A queued name may have been claimed or saved before it reaches the
    /// front. Never keep an identity handle to an already promoted project.
    pub(crate) fn recovery_offer(path: &Path) -> std::io::Result<Option<same_file::Handle>> {
        if !super::lease::Lease::available(path) {
            return Ok(None);
        }
        let file = same_file::Handle::from_path(path)?;
        // Promotion may have won between the first probe and opening the file.
        Ok(super::lease::Lease::available(path).then_some(file))
    }

    /// Retains the source until a durable Save or explicit discard. A second
    /// crash before the first periodic autosave must still leave recoverable data.
    pub fn from_recovery(path: &Path) -> Result<Self, ProjectError> {
        Self::adopt(path, None)
    }

    pub(crate) fn adopt(
        path: &Path,
        offered: Option<&same_file::Handle>,
    ) -> Result<Self, ProjectError> {
        let path = std::path::absolute(path)?;
        let lease = claim(&path, offered)?;
        let project = super::recover(&path)?;
        let mut document = Self::new(Project::default(), None);
        // Preserve the existing one-command recovery history and unsaved state.
        let _ = document
            .editor
            .apply("Recover", |current| -> Result<(), ()> {
                *current = project;
                Ok(())
            });
        document.autosave_file = path;
        document.checkpoint_lease = Some(lease);
        document.has_autosave = true;
        document.autosaved_revision = document.editor.revision();
        // The empty project before "Recover" was never saved. Undoing back to it
        // must not look saved: that would delete the only durable copy and close
        // without asking.
        document.unsaved_baseline = true;
        Ok(document)
    }

    pub(crate) fn discard_offered(
        path: &Path,
        offered: &same_file::Handle,
    ) -> Result<(), ProjectError> {
        let _lease = claim(path, Some(offered))?;
        std::fs::remove_file(path)?;
        Ok(())
    }

    pub(super) fn release_checkpoint_after_save(&mut self, saved: &Path) {
        let checkpoint = &self.autosave_file;
        if distinct_after_save(checkpoint.canonicalize(), saved.canonicalize(), || {
            same_file::is_same_file(checkpoint, saved)
        }) {
            self.discard_autosave();
        } else {
            // The checkpoint was promoted to the saved path, or identity is
            // uncertain. Retain that file and detach future checkpoint writes
            // and cleanup from it, including when no checkpoint was yet owned.
            self.autosave_file = fresh_checkpoint_path(Some(saved));
            self.release_lease();
        }
    }
}

/// Whether a checkpoint is a file other than the project just saved, so that
/// deleting it cannot touch the save. Compare names after atomic publication: a
/// distinct hardlink name now refers to the new saved file, while a directory
/// alias still names it. Some volumes cannot resolve the saved file's final name;
/// the open files' volume and file identities then decide. Anything uncertain,
/// including a checkpoint that cannot be resolved, counts as not distinct.
fn distinct_after_save(
    checkpoint: std::io::Result<PathBuf>,
    saved: std::io::Result<PathBuf>,
    same_file: impl FnOnce() -> std::io::Result<bool>,
) -> bool {
    match (checkpoint, saved) {
        (Ok(checkpoint), Ok(saved)) => checkpoint != saved,
        (Ok(_), Err(_)) => same_file().is_ok_and(|same| !same),
        (Err(_), _) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unresolvable() -> std::io::Result<PathBuf> {
        Err(std::io::Error::other("final path name unavailable"))
    }

    #[test]
    fn an_unresolvable_saved_name_falls_back_to_file_identity() {
        let directory = tempfile::tempdir().unwrap();
        let checkpoint = directory.path().join("checkpoint.ctproj");
        let saved = directory.path().join("saved.ctproj");
        std::fs::write(&checkpoint, b"checkpoint").unwrap();
        std::fs::write(&saved, b"saved").unwrap();
        // Distinct files by handle: the stale checkpoint is discarded.
        assert!(distinct_after_save(
            checkpoint.canonicalize(),
            unresolvable(),
            || same_file::is_same_file(&checkpoint, &saved),
        ));
        // The promoted checkpoint is the saved file itself: it is kept.
        assert!(!distinct_after_save(
            checkpoint.canonicalize(),
            unresolvable(),
            || same_file::is_same_file(&checkpoint, &checkpoint),
        ));
        // Identity that cannot be established at all keeps the file.
        assert!(!distinct_after_save(
            checkpoint.canonicalize(),
            unresolvable(),
            || Err(std::io::Error::other("no handle")),
        ));
    }

    #[test]
    fn resolvable_names_decide_and_an_unresolvable_checkpoint_is_kept() {
        let (a, b) = (PathBuf::from("a.ctproj"), PathBuf::from("b.ctproj"));
        let never = || -> std::io::Result<bool> { panic!("names decide") };
        assert!(distinct_after_save(Ok(a.clone()), Ok(b.clone()), never));
        assert!(!distinct_after_save(Ok(a.clone()), Ok(a.clone()), never));
        assert!(!distinct_after_save(unresolvable(), Ok(b), never));
        assert!(!distinct_after_save(unresolvable(), unresolvable(), never));
    }
}
