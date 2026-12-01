use std::fs::File;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};

use super::storage;
use super::{
    Descriptor, Publication, PublishedRecording, RecoveryCandidate, RecoveryState, RecoveryWarning,
    SessionPaths, Stage, State,
};
use serde::Serialize;

/// Where a recovery snapshot is written before it replaces `checkpoint.json`.
const CHECKPOINT_TEMPORARY: &str = "checkpoint.json.tmp";

#[derive(Debug)]
pub(super) struct Inner {
    pub dir: PathBuf,
    pub descriptor: Descriptor,
    pub paths: SessionPaths,
    // The OS releases this lease after the last clone drops, including process death.
    _lease: File,
    pub state: Mutex<State>,
    pub abandoned: bool,
}

#[derive(Debug, Clone)]
pub struct Session(pub(super) Arc<Inner>);

impl PartialEq for Session {
    fn eq(&self, other: &Self) -> bool {
        self.0.dir == other.0.dir
    }
}

impl Session {
    pub(super) fn new(
        dir: PathBuf,
        descriptor: Descriptor,
        lease: File,
        state: State,
        abandoned: bool,
    ) -> Self {
        let work = storage::working(&descriptor);
        Self(Arc::new(Inner {
            dir,
            descriptor,
            paths: SessionPaths {
                media: work.join("capture.mkv"),
                cursor: work.join("capture.ctcursor"),
            },
            _lease: lease,
            state: Mutex::new(state),
            abandoned,
        }))
    }

    pub fn id(&self) -> &str {
        &self.0.descriptor.id
    }
    pub fn paths(&self) -> &SessionPaths {
        &self.0.paths
    }

    pub(super) fn lock(&self) -> io::Result<MutexGuard<'_, State>> {
        self.0
            .state
            .lock()
            .map_err(|_| io::Error::other("recording state lock is poisoned"))
    }

    pub(super) fn candidate(&self) -> io::Result<Option<RecoveryCandidate>> {
        let state = self.lock()?;
        Ok(
            (state.stage != Stage::Acknowledged).then(|| RecoveryCandidate {
                id: self.id().to_owned(),
                output: self.0.descriptor.output.clone(),
                state: if state.stage == Stage::Published {
                    RecoveryState::PendingImport
                } else {
                    RecoveryState::Interrupted
                },
            }),
        )
    }

    /// Called only with packet progress returned by a successful writer checkpoint.
    /// Cursor bytes must come from a successful flush under its writer's mutex.
    pub fn checkpoint(
        &self,
        media: &ct_media::RecordingProgress,
        cursor_bytes: Option<u64>,
    ) -> io::Result<()> {
        self.checkpoint_with_sync(media, cursor_bytes, File::sync_all)
    }

    /// A failed snapshot leaves the previous `checkpoint.json` in place and the
    /// recorder retries it every 500 ms. Each attempt therefore writes one fixed
    /// temporary name and removes it on every error, so failures that persist (a
    /// filter driver refusing the write, a scanner holding the new file without
    /// delete sharing) can never pile up files in the session directory.
    fn checkpoint_with_sync(
        &self,
        media: &ct_media::RecordingProgress,
        cursor_bytes: Option<u64>,
        sync: impl FnOnce(&File) -> io::Result<()>,
    ) -> io::Result<()> {
        #[derive(Serialize)]
        struct Stream {
            index: usize,
            packets: u64,
            end: Option<ct_model::Time>,
        }
        #[derive(Serialize)]
        struct Checkpoint {
            media_bytes: u64,
            streams: Vec<Stream>,
            cursor_bytes: Option<u64>,
        }
        let state = self.lock()?;
        if state.stage != Stage::Recording {
            return Err(storage::invalid("recording has already ended"));
        }
        if media.streams.len() > 16
            || media.media_bytes > std::fs::metadata(&self.paths().media)?.len()
            || cursor_bytes.is_some_and(|count| {
                std::fs::metadata(&self.paths().cursor).map_or(true, |m| count > m.len())
            })
        {
            return Err(storage::invalid(
                "checkpoint exceeds successfully written data",
            ));
        }
        let value = Checkpoint {
            media_bytes: media.media_bytes,
            cursor_bytes,
            streams: media
                .streams
                .iter()
                .map(|stream| Stream {
                    index: stream.index,
                    packets: stream.packets,
                    end: stream.end,
                })
                .collect(),
        };
        let temporary = self.0.dir.join(CHECKPOINT_TEMPORARY);
        // An earlier attempt could not remove it (its file was held); it is ours
        // and is replaced, never appended to. While still held, this fails.
        match std::fs::remove_file(&temporary) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        // This replaces only our own checkpoint snapshot, never a user's recording.
        let result = storage::write_new_with_sync(&temporary, &value, sync)
            .and_then(|()| std::fs::rename(&temporary, self.0.dir.join("checkpoint.json")));
        if result.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        result
    }

    /// The caller has joined the mux worker and flushed/closed the input log first.
    pub fn finish(&self) -> io::Result<PublishedRecording> {
        self.finish_at(self.0.descriptor.output.clone())
    }

    /// Like [`Session::finish`], but when another recording took the requested name
    /// meanwhile (two instances that started in the same second chose the same one),
    /// this take is published as "<name> (2)", "<name> (3)", ... instead of failing.
    /// Existing files are never replaced.
    pub fn finish_unique(&self) -> io::Result<PublishedRecording> {
        let requested = &self.0.descriptor.output;
        let cursor = self.paths().cursor.exists();
        let mut refused = None;
        for number in 1..=MAX_NAME_ATTEMPTS {
            let path = if number == 1 {
                requested.clone()
            } else {
                numbered(requested, number)
            };
            // Both names must be free, so the media and its sidecar stay a pair.
            // Only a race inside this check still reaches the strict refusal.
            if path.try_exists()? || (cursor && path.with_extension("ctcursor").try_exists()?) {
                refused = Some(io::Error::from(io::ErrorKind::AlreadyExists));
                continue;
            }
            match self.finish_at(path) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    refused = Some(error);
                }
                other => return other,
            }
        }
        Err(refused.unwrap_or_else(|| io::Error::from(io::ErrorKind::AlreadyExists)))
    }

    fn finish_at(&self, output: std::path::PathBuf) -> io::Result<PublishedRecording> {
        let mut state = self.lock()?;
        if let Some(published) = self.published(&state)? {
            return Ok(published);
        }
        super::repair::validate_media(&self.paths().media).map_err(io::Error::other)?;
        let cursor = self.paths().cursor.exists();
        let publication = Publication {
            cursor_path: cursor.then(|| output.with_extension("ctcursor")),
            path: output,
            webcam: None,
            warnings: if cursor {
                Vec::new()
            } else {
                vec![RecoveryWarning::SidecarMissing]
            },
        };
        self.publish(
            &mut state,
            publication,
            &self.paths().media,
            cursor.then_some(self.paths().cursor.as_path()),
            &AtomicBool::new(false),
        )
    }

    pub(super) fn published(&self, state: &State) -> io::Result<Option<PublishedRecording>> {
        if !matches!(state.stage, Stage::Published | Stage::Acknowledged) {
            return Ok(None);
        }
        let publication = state
            .publication
            .as_ref()
            .ok_or_else(|| storage::invalid("publication is missing"))?;
        if !publication.path.is_file()
            || publication
                .cursor_path
                .as_ref()
                .is_some_and(|p| !p.is_file())
        {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "published recording file is missing",
            ));
        }
        Ok(Some(self.result(publication)))
    }

    pub(super) fn result(&self, publication: &Publication) -> PublishedRecording {
        PublishedRecording {
            path: publication.path.clone(),
            cursor_path: publication.cursor_path.clone(),
            webcam: publication.webcam.clone(),
            session: self.clone(),
            warnings: publication.warnings.clone(),
        }
    }

    pub(super) fn publish(
        &self,
        state: &mut State,
        publication: Publication,
        media: &std::path::Path,
        cursor: Option<&std::path::Path>,
        cancel: &AtomicBool,
    ) -> io::Result<PublishedRecording> {
        storage::cancelled(cancel)?;
        let prepared = State {
            stage: Stage::Prepared,
            publication: Some(publication.clone()),
        };
        storage::append_state(&self.0.dir, &prepared)?;
        *state = prepared;
        storage::publish(media, &publication.path, cancel)?;
        if let (Some(source), Some(target)) = (cursor, &publication.cursor_path) {
            storage::publish(source, target, cancel)?;
        }
        storage::cancelled(cancel)?;
        let complete = State {
            stage: Stage::Published,
            publication: Some(publication.clone()),
        };
        storage::append_state(&self.0.dir, &complete)?;
        *state = complete;
        Ok(self.result(&publication))
    }

    pub fn acknowledge(&self) -> io::Result<()> {
        let mut state = self.lock()?;
        if self.published(&state)?.is_none() {
            return Err(storage::invalid("recording has not been published"));
        }
        if state.stage != Stage::Acknowledged {
            let next = State {
                stage: Stage::Acknowledged,
                publication: state.publication.clone(),
            };
            storage::append_state(&self.0.dir, &next)?;
            *state = next;
        }
        // Only a healthy session can release its private staging files. Reclaimed
        // sessions retain their originals for inspection, even after recovery.
        // The durable import acknowledgment precedes deletion; repeated calls can
        // retry a partial cleanup without changing the acknowledged publication.
        if !self.0.abandoned {
            for path in [&self.paths().media, &self.paths().cursor] {
                match std::fs::remove_file(path) {
                    Ok(()) => {}
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error),
                }
            }
            // The emptied staging folder would otherwise stay beside the user's
            // recordings. Only a real, empty folder goes; anything else stays.
            let working = storage::working(&self.0.descriptor);
            if let Ok(metadata) = std::fs::symlink_metadata(&working)
                && metadata.is_dir()
                && !metadata.file_type().is_symlink()
                && !super::startup::is_reparse(&metadata)
            {
                match std::fs::remove_dir(&working) {
                    Ok(()) => {}
                    Err(error)
                        if matches!(
                            error.kind(),
                            io::ErrorKind::NotFound | io::ErrorKind::DirectoryNotEmpty
                        ) => {}
                    Err(error) => return Err(error),
                }
            }
        }
        Ok(())
    }

    /// Marks an explicit discard only after the caller removed/recycled the files.
    /// Dropping a session never invokes this and never deletes an original.
    pub fn discard(&self) -> io::Result<()> {
        let mut state = self.lock()?;
        if self.paths().media.exists() || self.paths().cursor.exists() {
            return Err(io::Error::other("discarded recording files still exist"));
        }
        if state.stage == Stage::Published {
            return Err(storage::invalid(
                "published recording cannot be discarded as unfinished",
            ));
        }
        let next = State {
            stage: Stage::Acknowledged,
            publication: None,
        };
        storage::append_state(&self.0.dir, &next)?;
        *state = next;
        Ok(())
    }
}

#[cfg(test)]
#[path = "session/checkpoint_tests.rs"]
mod checkpoint_tests;

/// Names tried after the requested one before a publication gives up.
const MAX_NAME_ATTEMPTS: u32 = 99;

/// "<stem> (<number>).<extension>" beside the requested output.
fn numbered(requested: &std::path::Path, number: u32) -> std::path::PathBuf {
    let stem = requested.file_stem().unwrap_or_default().to_string_lossy();
    let name = match requested.extension() {
        Some(extension) => format!("{stem} ({number}).{}", extension.to_string_lossy()),
        None => format!("{stem} ({number})"),
    };
    requested.with_file_name(name)
}
