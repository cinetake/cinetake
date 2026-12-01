//! A real paused recording worker and owned recovery files; no native producers.

use super::*;
use crate::markers::SharedCursorWriter;
use crate::recovery::startup_fixture::Fixture as Files;
use ct_model::cursor::CursorWriter;
use std::fs::OpenOptions;
use std::io::{BufWriter, ErrorKind, Write};
use std::sync::{Mutex, Weak, mpsc};
use std::time::{Duration, Instant};

mod launch;

pub(super) const WAIT: Duration = Duration::from_secs(5);
type Writer = SharedCursorWriter<BufWriter<std::fs::File>>;
type Outcome = Result<u64, String>;

pub(super) struct Snapshot {
    pub terminal: Option<Outcome>,
    pub cursor_retained: bool,
    pub lease_held: bool,
    pub stopping: bool,
}

pub(super) struct Running {
    pub clock: RecordingClock,
    pub stop: Arc<AtomicBool>,
    pub encoder: Option<Encoder>,
    files: Option<Files>,
    session_id: String,
    cursor: Weak<Mutex<CursorWriter<BufWriter<std::fs::File>>>>,
    terminal: mpsc::Receiver<Outcome>,
    outcome: Option<Outcome>,
    closed: bool,
}

impl Running {
    pub fn new(label: &str) -> Self {
        let (running, session) = Self::with_startup_session(label);
        drop(session);
        running
    }

    /// Retain the original caller's session for the real startup result boundary.
    /// Reclaiming it later would mark it abandoned and bypass empty-start checks.
    pub fn with_startup_session(label: &str) -> (Self, crate::recovery::Session) {
        let files = Files::new(label);
        let session = files.registry.begin(&files.output).unwrap();
        let startup_session = session.clone();
        let session_id = session.id().to_owned();
        let paths = session.paths().clone();
        let cursor: Writer = Arc::new(Mutex::new(
            CursorWriter::new(
                BufWriter::new(
                    OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&paths.cursor)
                        .unwrap(),
                ),
                16,
                16,
            )
            .unwrap(),
        ));
        let weak = Arc::downgrade(&cursor);
        let clock = RecordingClock::start();
        clock.pause();
        let stop = Arc::new(AtomicBool::new(false));
        let (send, terminal) = mpsc::channel();
        let encoder = launch::worker(session, cursor, clock.clone(), stop.clone(), send);
        let mut running = Self {
            clock,
            stop,
            encoder: Some(encoder),
            files: Some(files),
            session_id,
            cursor: weak,
            terminal,
            outcome: None,
            closed: false,
        };
        running.assert_healthy_checkpoint(&paths);
        (running, startup_session)
    }

    fn files(&self) -> &Files {
        self.files.as_ref().unwrap()
    }

    fn lease_held(&self) -> Result<bool, String> {
        match self.files().registry.claim(&self.session_id) {
            Ok(session) => {
                drop(session);
                Ok(false)
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => Ok(true),
            Err(error) => Err(format!("owned lease observation failed: {error}")),
        }
    }

    pub fn snapshot(&mut self) -> Snapshot {
        if self.outcome.is_none() {
            match self.terminal.try_recv() {
                Ok(result) => self.outcome = Some(result),
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.outcome = Some(Err("worker ended without its terminal result".into()));
                }
            }
        }
        Snapshot {
            terminal: self.outcome.clone(),
            cursor_retained: self.cursor.strong_count() != 0,
            lease_held: self.lease_held().expect("observe owned lease"),
            stopping: self.stop.load(Ordering::Acquire),
        }
    }

    /// The owned session directory holding `checkpoint.json`.
    pub fn session_dir(&self) -> std::path::PathBuf {
        self.files().registry.root().join(&self.session_id)
    }

    fn assert_healthy_checkpoint(&mut self, paths: &crate::recovery::SessionPaths) {
        let checkpoint = self.session_dir().join("checkpoint.json");
        let deadline = Instant::now() + WAIT;
        loop {
            let state = self.snapshot();
            assert!(
                state.terminal.is_none(),
                "worker ended before fault injection: {:?}",
                state.terminal
            );
            assert!(state.cursor_retained && state.lease_held && !state.stopping);
            match std::fs::read(&checkpoint) {
                Ok(bytes) => {
                    let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                    assert_eq!(value["streams"].as_array().unwrap().len(), 1);
                    assert_eq!(value["streams"][0]["packets"].as_u64(), Some(0));
                    assert!(value["streams"][0]["end"].is_null());
                    let media = value["media_bytes"].as_u64().unwrap();
                    let cursor = value["cursor_bytes"].as_u64().unwrap();
                    assert!(media > 0 && media <= paths.media.metadata().unwrap().len());
                    assert!(cursor > 0 && cursor <= paths.cursor.metadata().unwrap().len());
                    assert!(self.clock.is_paused());
                    return;
                }
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => panic!("owned checkpoint read failed: {error}"),
            }
            assert!(
                Instant::now() < deadline,
                "actual worker never produced a healthy checkpoint"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Runs before behavioral assertions even when the baseline detached its handle.
    /// Only a retained/transferred-back JoinHandle can be joined; a detached
    /// baseline instead proves real worker completion and all owned resource release.
    pub fn rescue(&mut self) -> Outcome {
        self.clock.stop();
        self.stop.store(true, Ordering::Release);
        let deadline = Instant::now() + WAIT;
        if self.outcome.is_none() {
            self.outcome = Some(
                self.terminal
                    .recv_timeout(WAIT)
                    .unwrap_or_else(|error| Err(format!("terminal worker result: {error}"))),
            );
        }
        let mut joined = None;
        if let Some(thread) = self.encoder.take() {
            while !thread.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(2));
            }
            if thread.is_finished() {
                joined = Some(
                    thread
                        .join()
                        .map_err(|_| "worker panicked".to_owned())
                        .and_then(|result| result.map_err(|error| error.to_string())),
                );
            } else {
                self.encoder = Some(thread);
            }
        }
        self.closed = self.cursor.strong_count() == 0 && !self.lease_held()?;
        if !self.closed || self.encoder.is_some() {
            return Err(
                "worker did not release all owned resources before the rescue deadline".into(),
            );
        }
        let outcome = self.outcome.clone().unwrap();
        if let Some(joined) = joined
            && joined != outcome
        {
            return Err(format!(
                "terminal/join disagreement: {outcome:?} / {joined:?}"
            ));
        }
        outcome
    }

    pub fn clean(mut self) {
        assert!(self.closed && self.encoder.is_none());
        self.files.take().unwrap().clean();
    }

    pub fn assert_recovery_retained(&self) {
        let candidates = self.files().registry.discover().unwrap();
        assert_eq!(
            candidates.len(),
            1,
            "existing headers remain recovery evidence"
        );
        assert_eq!(candidates[0].id, self.session_id);
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if !self.closed {
            let _ = self.rescue();
        }
        // Keep only our generated fixture for diagnosis rather than deleting
        // files that a genuinely stuck worker may still own. Do not panic in Drop.
        if !self.closed
            && let Some(files) = self.files.take()
        {
            let _ = writeln!(
                std::io::stderr(),
                "retaining unclosed generated startup fixture: {}",
                files.root.display()
            );
            std::mem::forget(files);
        }
    }
}
