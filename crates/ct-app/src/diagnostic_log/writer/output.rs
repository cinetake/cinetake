//! Whole-record cap and content-free status records, including visible loss.

use std::io::{self, Write};
use std::sync::atomic::Ordering;
use std::time::Duration;

use crossbeam_channel::{Receiver, RecvTimeoutError};

use super::{Reason, Report, State};
use crate::diagnostic_log::format::StageLine;

const FOOTER_RESERVE: usize = 160;
const HEADER: &[u8] = b"diagnostic version=1 scope=recorder_finish state=open\n";

struct Output<W> {
    writer: W,
    bytes: usize,
    limit: usize,
}

impl<W: Write> Output<W> {
    fn line(&mut self, bytes: &[u8]) -> io::Result<()> {
        if bytes.len() > self.limit.saturating_sub(self.bytes) {
            return Err(io::Error::other("diagnostic byte limit"));
        }
        let mut remaining = bytes;
        while !remaining.is_empty() {
            match self.writer.write(remaining) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(count) => {
                    self.bytes += count;
                    remaining = &remaining[count..];
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    fn fits(&self, bytes: &[u8]) -> bool {
        bytes.len() + FOOTER_RESERVE <= self.limit.saturating_sub(self.bytes)
    }
}

pub(super) fn run<W: Write>(
    writer: W,
    limit: usize,
    receiver: Receiver<StageLine>,
    state: &State,
) -> Report {
    let mut output = Output {
        writer,
        bytes: 0,
        limit,
    };
    let mut reason = if output.line(HEADER).is_ok() {
        Reason::Closed
    } else {
        Reason::WriteError
    };
    let mut reported_loss = 0;
    loop {
        if reason != Reason::Closed {
            state.accepting.store(false, Ordering::SeqCst);
        }
        match receiver.recv_timeout(Duration::from_millis(10)) {
            Ok(line) => {
                if reason != Reason::Closed {
                    state.lost.fetch_add(1, Ordering::Relaxed);
                    continue;
                }
                let loss = state.lost.load(Ordering::Relaxed);
                if loss != reported_loss {
                    let status = format!("diagnostic status=loss dropped={loss}\n");
                    if !output.fits(status.as_bytes()) {
                        reason = Reason::ByteLimit;
                    } else if output.line(status.as_bytes()).is_err() {
                        reason = Reason::WriteError;
                    } else {
                        reported_loss = loss;
                    }
                }
                if reason == Reason::Closed {
                    if !output.fits(line.bytes()) {
                        reason = Reason::ByteLimit;
                    } else if output.line(line.bytes()).is_err() {
                        reason = Reason::WriteError;
                    }
                }
                if reason != Reason::Closed {
                    state.lost.fetch_add(1, Ordering::Relaxed);
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {
                // Producer counter + closed flag prevents an in-flight pre-close
                // offer from being missed between an empty queue and worker exit.
                if !state.accepting.load(Ordering::SeqCst)
                    && state.producers.load(Ordering::SeqCst) == 0
                    && receiver.is_empty()
                {
                    break;
                }
            }
        }
    }
    state.accepting.store(false, Ordering::SeqCst);
    let lost = state.lost.load(Ordering::Relaxed);
    if lost != reported_loss {
        let line = format!("diagnostic status=loss dropped={lost}\n");
        if output.line(line.as_bytes()).is_err() {
            reason = Reason::WriteError;
        }
    }
    let status: &[u8] = match reason {
        Reason::Closed => b"diagnostic status=closed\n",
        Reason::ByteLimit => b"diagnostic status=byte_limit\n",
        Reason::WriteError => b"diagnostic status=write_error\n",
    };
    if output
        .line(status)
        .and_then(|()| output.writer.flush())
        .is_err()
    {
        reason = Reason::WriteError;
        // A failing medium may refuse this fixed status as well. The exit report
        // remains explicit; never include the OS diagnostic or recursively log.
        let _ = output.line(b"diagnostic status=write_error\n");
        let _ = output.writer.flush();
    }
    Report {
        reason,
        lost,
        bytes: output.bytes,
    }
}
