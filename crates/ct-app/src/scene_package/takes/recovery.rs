//! Explicit recovery of a started reservation, never an inferred new take.
//!
//! A pre-launch intent binds the managed recorder's requested output to its
//! existing workspace. Registry custody and immutable resource receipts then
//! bridge ordinary recording import to an explicitly confirmed saved checkpoint.
//! Missing legacy intent, partial receipts or ambiguous custody refuse; they are
//! not permission to attach a project or infer capture from a nonempty folder.

use super::{session::Session, workspace::Workspace};
use crate::EditorApp;
use ct_capture::recovery::{PublishedRecording, Registry};
use ct_model::Project;
use std::{
    fs::File,
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

mod checkpoint;
mod files;
mod receipt;
#[cfg(all(test, windows))]
mod tests;
pub(crate) use checkpoint::{Checkpoint, VerifiedCheckpoint};
use receipt::{Binding, Custody, Resources};

const START: &str = "recovery-start.json";
const CUSTODY: &str = "recovery-custody.json";
const RESOURCES: &str = "recovery-resources.json";
const MAX_RECEIPT: u64 = 64 * 1024;
const MAX_PROJECT: u64 = 64 * 1024 * 1024;
const MAX_RESOURCE: u64 = 20 * 1024 * 1024 * 1024;

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
fn check(cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Acquire) {
        Err(io::Error::from(io::ErrorKind::Interrupted))
    } else {
        Ok(())
    }
}

/// Call after selecting the exact managed output, BEFORE native recorder start.
/// This records intent only: it neither starts nor completes a reservation.
/// A different later output never replaces an earlier intent; reserve a new take.
pub(crate) fn bind_start(
    session: &Session,
    take_id: &str,
    output: &Path,
    project: &Path,
    cancel: &AtomicBool,
) -> io::Result<()> {
    check(cancel)?;
    let take = receipt::take(session, take_id, false)?;
    if take.recorded_at.is_some() {
        return Err(invalid(
            "a started take cannot acquire a new recording intent",
        ));
    }
    let paths = session.paths(take_id)?;
    let binding = Binding::new(session, take, output, project)?;
    let _pins = crate::scene_package::store::pin_destination_parent(&paths.project)?;
    // The ordinary edit file is intentionally not held open after this call:
    // Document::save_as must remain able to atomically replace it.
    let _project = files::plain(project)?;
    if output.try_exists()? {
        return Err(invalid("guided recording output already exists"));
    }
    files::retain_or_write(&paths.directory.join(START), &binding, cancel)?;
    Ok(())
}

/// Worker-only bridge for the matching guided native Take owner, before ordinary
/// import/checkpoint/acknowledgement. The caller supplies the actual managed
/// publication, never a reconstructed path-only DTO. It must already have recorded
/// that owner's actual start timestamp in the session ledger.
///
/// Retain the returned source/receipt/managed pins through import and acknowledgement.
/// No editable project handle is retained, so its ordinary Save remains available.
pub(crate) fn remember_publication(
    session: &Session,
    take_id: &str,
    recording: &PublishedRecording,
    cancel: &AtomicBool,
) -> io::Result<RememberedPublication> {
    check(cancel)?;
    receipt::take(session, take_id, true)?;
    let paths = session.paths(take_id)?;
    let directories = crate::scene_package::store::pin_destination_parent(&paths.project)?;
    let (binding, start_file) = files::read::<Binding>(&paths.directory.join(START), cancel)?;
    if binding.take_id != take_id {
        return Err(invalid("recording intent belongs to another reserved take"));
    }
    binding.validate(session)?;
    let custody = Custody::new(&binding, recording.session.id())?;
    let custody_path = paths.directory.join(CUSTODY);
    // An ordinary publication must equal its pre-launch intended output. A
    // repaired sibling is authorized only by custody remembered before repair;
    // its location alone cannot associate an unrelated recording with this take.
    let previous = match files::read::<Custody>(&custody_path, cancel) {
        Ok((previous, file)) => {
            if previous != custody {
                return Err(invalid(
                    "managed publication conflicts with remembered custody",
                ));
            }
            Some(file)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    if previous.is_none() && recording.path != binding.output {
        return Err(invalid(
            "publication does not match the assigned recording output",
        ));
    }
    let resources = Resources::capture(&binding, &custody, recording, cancel)?;
    let custody_file = match previous {
        Some(file) => file,
        None => files::retain_or_write(&custody_path, &custody, cancel)?,
    };
    let resource_file =
        files::retain_or_write(&paths.directory.join(RESOURCES), &resources.receipt, cancel)?;
    Ok(RememberedPublication {
        _resources: resources,
        _receipts: vec![start_file, custody_file, resource_file],
        _directories: directories,
        _managed: recording.session.clone(),
    })
}

pub(crate) struct RememberedPublication {
    _resources: Resources,
    _receipts: Vec<File>,
    _directories: Vec<File>,
    _managed: ct_capture::recovery::Session,
}
impl RememberedPublication {
    /// Recheck on adoption/completion. Managed pins permit removal of the private
    /// publication link but never authorize replacement of the published name.
    pub(crate) fn validate_names(&self) -> io::Result<()> {
        self._resources.validate_names()
    }
}

/// Worker-only: repairs/probes managed media and hashes its exact published bytes.
/// The caller opens ONLY project_path(), imports recording() through the ordinary
/// managed path, saves that same workspace, then requests a checkpoint review.
pub(crate) fn recover(
    session: &Session,
    take_id: &str,
    registry: &Registry,
    cancel: &AtomicBool,
) -> io::Result<Recovered> {
    check(cancel)?;
    receipt::take(session, take_id, true)?;
    let paths = session.paths(take_id)?;
    let directories = crate::scene_package::store::pin_destination_parent(&paths.project)?;
    let (binding, start_file) = files::read::<Binding>(&paths.directory.join(START), cancel)?;
    if binding.take_id != take_id {
        return Err(invalid("recording intent belongs to another reserved take"));
    }
    binding.validate(session)?;
    let custody_path = paths.directory.join(CUSTODY);
    let (custody, custody_file, managed) = match files::read::<Custody>(&custody_path, cancel) {
        Ok((custody, file)) => {
            custody.validate(&binding)?;
            let managed = registry.claim(&custody.registry_id)?;
            (custody, file, managed)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            // Discovery ignores live leases. Exact requested output matching,
            // not directory scanning or filename resemblance, grants admission.
            let candidates = registry.discover()?;
            check(cancel)?;
            let mut matching = candidates.iter().filter(|c| c.output == binding.output);
            let candidate = matching.next().ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "no managed recovery matches this take intent",
                )
            })?;
            if matching.next().is_some() {
                return Err(invalid(
                    "more than one managed recording matches this take intent",
                ));
            }
            // Claim before persisting custody, closing the discover/claim race.
            let managed = registry.claim(&candidate.id)?;
            let custody = Custody::new(&binding, managed.id())?;
            let file = files::retain_or_write(&custody_path, &custody, cancel)?;
            (custody, file, managed)
        }
        Err(error) => return Err(error),
    };
    custody.validate(&binding)?;
    check(cancel)?;
    let recording = managed.recover(cancel).map_err(io::Error::other)?;
    let resources = Resources::capture(&binding, &custody, &recording, cancel)?;
    let resource_file =
        files::retain_or_write(&paths.directory.join(RESOURCES), &resources.receipt, cancel)?;
    Ok(Recovered {
        binding,
        recording,
        resources,
        _receipts: vec![start_file, custody_file, resource_file],
        _directories: directories,
    })
}

pub(crate) struct Recovered {
    binding: Binding,
    recording: PublishedRecording,
    resources: Resources,
    _receipts: Vec<File>,
    _directories: Vec<File>,
}
impl Recovered {
    pub(crate) fn take_id(&self) -> &str {
        &self.binding.take_id
    }
    pub(crate) fn project_path(&self) -> &Path {
        &self.binding.project
    }
    pub(crate) fn recording(&self) -> PublishedRecording {
        self.recording.clone()
    }
    pub(crate) fn validate_names(&self) -> io::Result<()> {
        self.resources.validate_names()
    }
    /// Capture only from an exact current workspace after ordinary import and Save.
    /// Root retains this token through worker verification and explicit confirmation.
    pub(crate) fn checkpoint(
        &self,
        workspace: &Workspace,
        app: &EditorApp,
    ) -> io::Result<Checkpoint> {
        self.validate_names()?;
        checkpoint::capture(self, workspace, app)
    }
}

pub(crate) fn has_start_intent(session: &Session, take_id: &str) -> io::Result<bool> {
    session.paths(take_id)?.directory.join(START).try_exists()
}
