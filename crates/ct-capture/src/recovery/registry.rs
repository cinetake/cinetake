use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use super::storage::{self, DESCRIPTOR, JOURNAL};
use super::{Descriptor, RecoveryCandidate, RecoveryState, Session, Stage, State};

const DISMISSED: &str = "dismissed";

mod dismiss;
#[cfg(test)]
mod tests;

#[derive(Debug, Clone)]
pub struct Registry {
    root: PathBuf,
}

impl Registry {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn begin(&self, output: &Path) -> io::Result<Session> {
        self.begin_with(output, File::sync_all)
    }

    fn begin_with(
        &self,
        output: &Path,
        sync_initial_state: impl FnOnce(&File) -> io::Result<()>,
    ) -> io::Result<Session> {
        let output = std::path::absolute(output)?;
        if output.exists() || output.with_extension("ctcursor").exists() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "recording destination exists",
            ));
        }
        std::fs::create_dir_all(&self.root)?;
        std::fs::create_dir_all(
            output
                .parent()
                .ok_or_else(|| storage::invalid("output has no parent"))?,
        )?;
        let (id, dir) = loop {
            let id = storage::identifier();
            let dir = self.root.join(&id);
            match std::fs::create_dir(&dir) {
                Ok(()) => break (id, dir),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        };
        let lease = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(dir.join("lease"))?;
        storage::lock(&lease)?;
        let descriptor = Descriptor {
            version: 1,
            id,
            output,
        };
        std::fs::create_dir(storage::working(&descriptor))?;
        let state = State {
            stage: Stage::Recording,
            publication: None,
        };
        storage::write_new_with_sync(&dir.join(JOURNAL), &state, sync_initial_state)?;
        storage::publish_descriptor(&dir, &descriptor)?;
        Ok(Session::new(dir, descriptor, lease, state, false))
    }

    /// Does no native process inspection, media probing or file mutation. A session
    /// must be claimed again before recovery, closing the scan-to-action race.
    pub fn discover(&self) -> io::Result<Vec<RecoveryCandidate>> {
        let entries = match std::fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut candidates = Vec::new();
        for entry in entries {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let id = entry.file_name().to_string_lossy().into_owned();
            if !storage::valid_id(&id) {
                continue;
            }
            if entry.path().join(DISMISSED).is_file() {
                continue;
            }
            // begin publishes its descriptor after the initial journal is
            // synced and while the lease is still held. A directory interrupted before that
            // boundary does not enter normal discovery.
            if !entry.path().join(DESCRIPTOR).is_file() {
                continue;
            }
            match self.claim_offered(&id) {
                Ok(Some(session)) => {
                    if let Some(candidate) = session.candidate()? {
                        candidates.push(candidate);
                    }
                }
                Ok(None) => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(error) => candidates.push(RecoveryCandidate {
                    id,
                    output: entry.path(),
                    state: RecoveryState::Unavailable(error.to_string()),
                }),
            }
            if candidates.len() > 4096 {
                return Err(storage::invalid("too many unfinished recordings"));
            }
        }
        candidates.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(candidates)
    }

    /// Permanently hides an offer without deleting or acknowledging its files.
    /// The separate marker also works when the descriptor or journal is damaged.
    pub fn dismiss(&self, id: &str) -> io::Result<()> {
        dismiss::dismiss(self, id)
    }

    /// Claims a cached discovery offer only if it is still actionable. Guided
    /// recovery with remembered custody uses `claim` to reopen acknowledged media.
    pub fn claim_offered(&self, id: &str) -> io::Result<Option<Session>> {
        let (dir, lease) = self.lock_session(id)?;
        // Dismiss works even when the descriptor or journal cannot be read.
        // Observe its durable marker under the same lease before parsing either.
        if dir.join(DISMISSED).is_file() {
            return Ok(None);
        }
        let session = Self::read_claimed(dir, lease)?;
        if session.lock()?.stage == Stage::Acknowledged {
            return Ok(None);
        }
        Ok(Some(session))
    }

    pub fn claim(&self, id: &str) -> io::Result<Session> {
        let (dir, lease) = self.lock_session(id)?;
        Self::read_claimed(dir, lease)
    }

    fn lock_session(&self, id: &str) -> io::Result<(PathBuf, File)> {
        if !storage::valid_id(id) {
            return Err(storage::invalid("invalid session identifier"));
        }
        let dir = self.root.join(id);
        let lease = OpenOptions::new()
            .read(true)
            .write(true)
            .open(dir.join("lease"))?;
        storage::lock(&lease)?;
        Ok((dir, lease))
    }

    fn read_claimed(dir: PathBuf, lease: File) -> io::Result<Session> {
        let descriptor = storage::read_descriptor(&dir)?;
        let state = storage::read_state(&dir)?;
        Ok(Session::new(dir, descriptor, lease, state, true))
    }
}
