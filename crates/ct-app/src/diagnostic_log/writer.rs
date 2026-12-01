//! Bounded handoff; only the background worker owns the diagnostic file.

mod output;

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::Path;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
};
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, bounded};

use super::format::StageLine;

pub(super) const BYTE_LIMIT: usize = 1024 * 1024;
const QUEUE_LENGTH: usize = 128;
const EXIT_WAIT: Duration = Duration::from_millis(500);

struct State {
    accepting: AtomicBool,
    producers: AtomicUsize,
    lost: AtomicU64,
}

#[derive(Clone)]
pub(super) struct Producer {
    sender: Sender<StageLine>,
    state: Arc<State>,
}

impl Producer {
    pub fn offer(&self, line: StageLine) {
        // The short counter spans only atomics and try_send. Shutdown can detect
        // a pre-close producer without waiting for formatting, I/O or a lock.
        self.state.producers.fetch_add(1, Ordering::SeqCst);
        if self.state.accepting.load(Ordering::SeqCst) && self.sender.try_send(line).is_err() {
            self.state.lost.fetch_add(1, Ordering::Relaxed);
        }
        self.state.producers.fetch_sub(1, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reason {
    Closed,
    ByteLimit,
    WriteError,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Report {
    pub reason: Reason,
    pub lost: u64,
    pub bytes: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Drain {
    Complete(Report),
    TimedOut,
}

pub(super) struct WriterGuard {
    state: Arc<State>,
    done: Receiver<Report>,
}

impl WriterGuard {
    pub fn close(&self) {
        self.state.accepting.store(false, Ordering::SeqCst);
    }

    pub fn finish(self) -> Drain {
        self.finish_with_timeout(EXIT_WAIT)
    }

    fn finish_with_timeout(self, timeout: Duration) -> Drain {
        self.close();
        match self.done.recv_timeout(timeout) {
            Ok(report) => Drain::Complete(report),
            Err(_) => Drain::TimedOut,
        }
        // A blocked native write cannot make GUI exit join this worker forever.
    }
}

impl Drop for WriterGuard {
    fn drop(&mut self) {
        self.close();
    }
}

pub(super) fn open(path: &Path) -> io::Result<(Producer, WriterGuard)> {
    super::path::validate(path)?;
    let file = OpenOptions::new().create_new(true).write(true).open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "regular diagnostic file required",
        ));
    }
    // A failed spawn closes this newly created file but does not delete any
    // pathname, which might already have been moved or replaced externally.
    start(file, BYTE_LIMIT, QUEUE_LENGTH, |work| {
        std::thread::Builder::new()
            .name("recorder-stage-log".into())
            .spawn(work)
    })
}

fn start<W: Write + Send + 'static>(
    writer: W,
    limit: usize,
    queue: usize,
    spawn: impl FnOnce(Box<dyn FnOnce() + Send>) -> io::Result<std::thread::JoinHandle<()>>,
) -> io::Result<(Producer, WriterGuard)> {
    let (sender, receiver) = bounded(queue);
    let (finished, done) = bounded(1);
    let state = Arc::new(State {
        accepting: AtomicBool::new(true),
        producers: AtomicUsize::new(0),
        lost: AtomicU64::new(0),
    });
    let thread_state = state.clone();
    let _detached = spawn(Box::new(move || {
        let report = output::run(writer, limit, receiver, &thread_state);
        let _ = finished.try_send(report);
    }))?;
    Ok((
        Producer {
            sender,
            state: state.clone(),
        },
        WriterGuard { state, done },
    ))
}

#[cfg(test)]
mod tests;
