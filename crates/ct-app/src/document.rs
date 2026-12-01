//! The open project file: path, undo history, saving and autosave.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

mod lease;
#[cfg(test)]
mod new_save_tests;
mod recovery;

use crate::scoped_editor::ScopedEditor;
use ct_model::{Project, ProjectError};

/// How often unsaved changes are written to the autosave folder.
pub const AUTOSAVE_INTERVAL: Duration = Duration::from_secs(90);
static DOCUMENT_SEQUENCE: AtomicU64 = AtomicU64::new(0);

pub fn is_project_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(ct_brand::PROJECT_EXT))
}

pub struct Document {
    instance_id: u64,
    pub path: Option<PathBuf>,
    pub editor: ScopedEditor,
    /// Autosave file of this document (created on first autosave).
    autosave_file: PathBuf,
    last_autosave: Instant,
    autosaved_revision: u64,
    /// A successfully published checkpoint at `autosave_file` is still owned.
    has_autosave: bool,
    checkpoint_lease: Option<lease::Lease>,
    cleanup_retry: Option<Instant>,
    /// The history's clean state was never saved (a template or a recovered
    /// project), so even undoing back to it leaves unsaved work until a Save.
    unsaved_baseline: bool,
    /// The last autosave attempt failed; the next success clears it.
    autosave_failed: bool,
}

impl Document {
    pub fn new(project: Project, path: Option<PathBuf>) -> Self {
        let instance_id = DOCUMENT_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let autosave_file = recovery::fresh_checkpoint_path(path.as_deref());
        Self {
            instance_id,
            path,
            editor: ScopedEditor::new(project),
            autosave_file,
            last_autosave: Instant::now(),
            autosaved_revision: 0,
            has_autosave: false,
            checkpoint_lease: None,
            cleanup_retry: None,
            unsaved_baseline: false,
            autosave_failed: false,
        }
    }

    /// Runtime identity for delayed UI targets; never serialized into a project.
    pub fn instance_id(&self) -> u64 {
        self.instance_id
    }

    pub fn open(path: &Path) -> Result<Self, ProjectError> {
        let path = std::path::absolute(path)?;
        let project = Project::load(&path)?;
        Ok(Self::new(project, Some(path)))
    }

    /// A template starts a new unsaved document without creating an undo command.
    pub fn from_template(project: Project) -> Self {
        let mut document = Self::new(project, None);
        document.unsaved_baseline = true;
        document.autosaved_revision = u64::MAX;
        document
    }

    pub fn project(&self) -> &Project {
        self.editor.project()
    }

    pub fn root_project(&self) -> &Project {
        self.editor.root_project()
    }

    /// Display name: file name without extension, or the localized "Untitled".
    pub fn name(&self) -> String {
        self.path
            .as_deref()
            .and_then(Path::file_stem)
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| ct_i18n::tr("toolbar-untitled"))
    }

    pub fn is_dirty(&self) -> bool {
        self.unsaved_baseline || self.editor.is_dirty()
    }

    pub fn save_as(&mut self, path: &Path) -> Result<(), ProjectError> {
        self.save_as_in_recovery_directories(path, &recovery_directories())
    }

    /// Publishes only a new ordinary project file, without replacing any entry.
    /// Managed recovery destinations require the existing explicit Save workflow.
    pub fn save_as_new(&mut self, path: &Path) -> Result<(), ProjectError> {
        self.save_as_new_in(path, &recovery_directories())
    }

    fn save_as_new_in(&mut self, path: &Path, directories: &[PathBuf]) -> Result<(), ProjectError> {
        let absolute = std::path::absolute(path)?;
        let path = absolute.as_path();
        if lease::managed_parent(path, directories)? {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "new-file automation save refuses recovery storage",
            )
            .into());
        }
        let parent = path
            .parent()
            .ok_or_else(|| std::io::Error::other("missing parent"))?;
        let json = self.root_project().to_json(Some(parent))?;
        let mut stage = tempfile::NamedTempFile::new_in(parent)?;
        stage.write_all(json.as_bytes())?;
        stage.as_file().sync_all()?;
        stage.persist_noclobber(path).map_err(|e| e.error)?;
        self.path = Some(path.to_owned());
        self.editor.mark_saved();
        self.unsaved_baseline = false;
        self.release_checkpoint_after_save(path);
        Ok(())
    }

    fn save_as_in_recovery_directories(
        &mut self,
        path: &Path,
        recovery_directories: &[PathBuf],
    ) -> Result<(), ProjectError> {
        let absolute = std::path::absolute(path)?;
        let path = absolute.as_path();
        // Discard releases the lease but leaves the reserved name for the next
        // autosave. Explicit Save As there must promote the name even when empty.
        let reserved = if self.checkpoint_lease.is_none()
            && recovery::at_reserved_name(path, &self.autosave_file)?
        {
            Some(lease::Lease::acquire(&self.autosave_file)?)
        } else {
            None
        };
        if let Some(lease) = self.checkpoint_lease.as_ref().or(reserved.as_ref())
            && lease.matches(path)?
        {
            let json = self.root_project().to_json(path.parent())?;
            lease.promote(path, &json)?;
        } else if let Some(destination) = lease::Lease::for_save(path, recovery_directories)? {
            // A foreign active checkpoint refuses before any document or file
            // changes. Keep the destination lease throughout atomic publication.
            if destination.promoted()? {
                self.root_project().save(path)?;
            } else {
                let json = self.root_project().to_json(path.parent())?;
                destination.promote(path, &json)?;
            }
        } else {
            self.root_project().save(path)?;
        }
        self.path = Some(path.to_owned());
        self.editor.mark_saved();
        self.unsaved_baseline = false;
        self.release_checkpoint_after_save(path);
        Ok(())
    }

    /// Writes an autosave copy when there are unsaved changes and the interval passed.
    /// Returns the error of a failed write that begins a run of failures, so the
    /// user learns once that crash protection stopped; later retries stay quiet
    /// until a write succeeds again.
    pub fn autosave_if_due(&mut self) -> Option<ProjectError> {
        if !self.is_dirty() {
            // Undo may return to the saved history state after a dirty recovery
            // copy was written. Do not offer that discarded edit after a crash.
            if self.has_autosave
                && self
                    .cleanup_retry
                    .is_none_or(|retry| Instant::now() >= retry)
            {
                self.discard_autosave();
            }
            return None;
        }
        if self.editor.revision() == self.autosaved_revision
            || self.last_autosave.elapsed() < AUTOSAVE_INTERVAL
        {
            return None;
        }
        let result = self.write_checkpoint(&self.autosave_file.clone());
        match result {
            Ok(()) => {
                log::info!("autosaved to {}", self.autosave_file.display());
                None
            }
            Err(err) => {
                // Retry later without acknowledging a revision that did not reach disk.
                self.last_autosave = Instant::now();
                log::warn!("autosave failed: {err}");
                (!std::mem::replace(&mut self.autosave_failed, true)).then_some(err)
            }
        }
    }

    /// Makes the next autosave due now and points it at `path` (app-level tests).
    #[cfg(test)]
    pub(crate) fn make_autosave_due_at(&mut self, path: PathBuf) {
        self.autosave_file = path;
        self.last_autosave -= AUTOSAVE_INTERVAL;
    }

    /// Checkpoints an imported recording before its recovery registry is acknowledged.
    /// The application supplies the directory, allowing isolated tests and portable
    /// platform data paths. This does not mark the user's document saved.
    pub fn checkpoint_recovery_in(&mut self, directory: &Path) -> Result<(), ProjectError> {
        let name = self
            .autosave_file
            .file_name()
            .expect("autosave has a file name");
        let path = directory.join(name);
        self.write_checkpoint(&path)
    }

    fn write_checkpoint(&mut self, path: &Path) -> Result<(), ProjectError> {
        let directory = path.parent().unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(directory)?;
        let new_lease = match &self.checkpoint_lease {
            Some(lease) if lease.matches(path)? => None,
            _ => Some(lease::Lease::acquire(path)?),
        };
        // Absolute media paths: this directory is unrelated to the project folder.
        let json = self.root_project().to_json(None)?;
        let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
        temporary.write_all(json.as_bytes())?;
        temporary.as_file().sync_all()?;
        // A recovery dialog may still hold an identity handle to the previous
        // generation. Publish with the same rename used for a promoted checkpoint.
        let (file, stage) = temporary.keep().map_err(|error| error.error)?;
        drop(file);
        if let Err(error) = std::fs::rename(&stage, path) {
            let _ = std::fs::remove_file(stage);
            return Err(error.into());
        }
        if let Some(new_lease) = new_lease {
            // The destination is durably published and leased before relinquishing
            // the previous name. An undeletable previous checkpoint remains recoverable.
            self.discard_autosave();
            self.checkpoint_lease = Some(new_lease);
        }
        self.autosave_file = path.to_owned();
        self.has_autosave = true;
        self.autosave_failed = false;
        self.cleanup_retry = None;
        self.last_autosave = Instant::now();
        self.autosaved_revision = self.editor.revision();
        Ok(())
    }

    fn release_lease(&mut self) {
        self.has_autosave = false;
        self.cleanup_retry = None;
        self.checkpoint_lease = None;
    }

    /// Deletes this document's autosave file (after saving or discarding changes).
    pub fn discard_autosave(&mut self) {
        if !self.has_autosave {
            return;
        }
        match std::fs::remove_file(&self.autosave_file) {
            Ok(()) => self.release_lease(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => self.release_lease(),
            Err(error) => {
                log::warn!("autosave cleanup failed: {error}");
                self.cleanup_retry = Some(Instant::now() + AUTOSAVE_INTERVAL);
            }
        }
    }
}

/// Folder for autosave files.
pub fn autosave_dir() -> Option<PathBuf> {
    crate::settings::app_dirs().map(|d| d.data_local_dir().join(AUTOSAVE_FOLDER))
}

/// Name of the autosave folder in the data folder.
const AUTOSAVE_FOLDER: &str = "autosave";

#[cfg(test)]
#[path = "document/checkpoint_tests.rs"]
mod checkpoint_tests;

#[cfg(test)]
#[path = "document/ownership.rs"]
mod ownership;

#[cfg(test)]
mod foreign_save;

#[cfg(test)]
mod rootless_save;

#[cfg(test)]
#[path = "document/recovery_owner_process.rs"]
mod recovery_owner_process;

#[cfg(test)]
#[path = "document/promotion_storage.rs"]
mod promotion_storage;

#[cfg(test)]
#[path = "document/autosave_saved_tests.rs"]
mod autosave_saved_tests;

/// Autosave files left behind by a previous session (crash or forced exit), also by a
/// version under one of the product's earlier names.
pub fn recoverable_files() -> Vec<PathBuf> {
    autosave_files_in(&recovery_directories())
}

fn recovery_directories() -> Vec<PathBuf> {
    let previous = crate::settings::previous_app_dirs();
    autosave_dir()
        .into_iter()
        .chain(
            previous
                .iter()
                .map(|d| d.data_local_dir().join(AUTOSAVE_FOLDER)),
        )
        .collect()
}

/// The project files in `dirs`, folder by folder, each folder's sorted.
fn autosave_files_in(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut all = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == ct_brand::PROJECT_EXT))
            .filter(|p| lease::Lease::available(p))
            .collect();
        files.sort();
        all.extend(files);
    }
    all
}

/// Loads an autosave file as an untitled project.
pub fn recover(path: &Path) -> Result<Project, ProjectError> {
    let json = std::fs::read_to_string(path)?;
    Project::from_json(&json, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_handoff_writes_an_immediate_recoverable_project() {
        let directory = tempfile::tempdir().unwrap();
        let mut doc = Document::new(Project::default(), None);
        doc.autosave_file = directory.path().join("handoff.ctproj");
        doc.editor
            .apply("Place recording", |project| -> Result<(), ()> {
                project.timeline.add_track(0);
                Ok(())
            })
            .unwrap();
        doc.checkpoint_recovery_in(directory.path()).unwrap();
        assert!(
            doc.autosave_file.exists(),
            "a published recording needs a durable project immediately"
        );
        assert_eq!(
            recover(&doc.autosave_file).unwrap().timeline,
            doc.root_project().timeline
        );
        assert!(
            doc.is_dirty(),
            "a recovery checkpoint does not mark the user's project saved"
        );
    }

    #[test]
    fn failed_checkpoint_keeps_the_revision_eligible_for_retry() {
        let directory = tempfile::tempdir().unwrap();
        let blocked = directory.path().join("not-a-directory");
        std::fs::write(&blocked, b"preserve").unwrap();
        let mut doc = Document::new(Project::default(), None);
        doc.autosave_file = blocked.join("handoff.ctproj");
        doc.editor
            .apply("Place recording", |project| -> Result<(), ()> {
                project.timeline.add_track(0);
                Ok(())
            })
            .unwrap();
        doc.last_autosave -= AUTOSAVE_INTERVAL;
        let before = doc.autosaved_revision;
        doc.autosave_if_due();
        assert_eq!(
            doc.autosaved_revision, before,
            "failed writes must not acknowledge a revision"
        );
        assert_eq!(std::fs::read(blocked).unwrap(), b"preserve");
    }

    #[test]
    fn a_failing_autosave_is_reported_once_per_run_of_failures() {
        let directory = tempfile::tempdir().unwrap();
        let blocked = directory.path().join("not-a-directory");
        std::fs::write(&blocked, b"preserve").unwrap();
        let mut doc = Document::new(Project::default(), None);
        let due_change = |doc: &mut Document, path: PathBuf| {
            doc.editor
                .apply("Add track", |project| -> Result<(), ()> {
                    project.timeline.add_track(0);
                    Ok(())
                })
                .unwrap();
            doc.make_autosave_due_at(path);
        };
        due_change(&mut doc, blocked.join("first.ctproj"));
        assert!(
            doc.autosave_if_due().is_some(),
            "the first failure is reported"
        );
        due_change(&mut doc, blocked.join("first.ctproj"));
        assert!(
            doc.autosave_if_due().is_none(),
            "a retry that fails again stays quiet"
        );
        let writable = directory.path().join("written.ctproj");
        due_change(&mut doc, writable.clone());
        assert!(doc.autosave_if_due().is_none());
        assert!(writable.is_file(), "the retry after the failures succeeded");
        due_change(&mut doc, blocked.join("again.ctproj"));
        assert!(
            doc.autosave_if_due().is_some(),
            "a new failure after a success is reported again"
        );
        assert_eq!(std::fs::read(&blocked).unwrap(), b"preserve");
    }

    #[test]
    fn save_marks_clean_and_names_follow_path() {
        let dir = std::env::temp_dir().join(format!("ct-doc-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut doc = Document::new(Project::default(), None);
        doc.editor
            .apply("Add track", |p| -> Result<(), ()> {
                p.timeline.add_track(0);
                Ok(())
            })
            .unwrap();
        assert!(doc.is_dirty());
        let path = dir.join("My Video.ctproj");
        doc.save_as(&path).unwrap();
        assert!(!doc.is_dirty());
        assert_eq!(doc.name(), "My Video");
        let reopened = Document::open(&path).unwrap();
        assert_eq!(reopened.project(), doc.project());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn autosaves_of_all_folders_are_offered() {
        // The current folder, one of an earlier product name, and one that is missing.
        let root = std::env::temp_dir().join(format!("ct-autosave-test-{}", std::process::id()));
        let (current, earlier) = (root.join("current"), root.join("earlier"));
        for dir in [&current, &earlier] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let file = |dir: &Path, name: &str| {
            let path = dir.join(name);
            std::fs::write(&path, "{}").unwrap();
            path
        };
        let b = file(&current, "b.ctproj");
        let a = file(&current, "a.ctproj");
        file(&current, "notes.txt");
        let old = file(&earlier, "untitled-1.ctproj");
        let found = autosave_files_in(&[current, root.join("missing"), earlier]);
        assert_eq!(found, [a, b, old]);
        let _ = std::fs::remove_dir_all(&root);
    }
}
