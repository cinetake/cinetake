//! Optional, bounded recorder file diagnostics for GUI startup only.

mod format;
mod path;
mod writer;

use std::path::PathBuf;

use log::{LevelFilter, Log, Metadata, Record};

use format::StageLine;
use writer::{Producer, WriterGuard};

const TARGET: &str = "ct_capture::recorder::finish";
const AUDIO_TARGET: &str = "ct_capture::recorder::audio_summary";

/// Keep this guard alive until after `eframe::run_native` returns.
pub(crate) struct Guard(Option<WriterGuard>);

impl Guard {
    pub fn finish(&mut self) {
        let Some(writer) = self.0.take() else { return };
        match writer.finish() {
            writer::Drain::Complete(report)
                if report.reason == writer::Reason::Closed && report.lost == 0 => {}
            writer::Drain::Complete(_) => {
                log::warn!("Recorder stage diagnostics reported loss, a limit or a write failure")
            }
            writer::Drain::TimedOut => {
                log::warn!("Recorder stage diagnostics did not drain before the exit deadline")
            }
        }
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        // A panic never waits on diagnostic output. Ordinary main explicitly
        // calls finish; unexpected teardown only tells the worker to stop.
        if let Some(writer) = self.0.take() {
            writer.close();
        }
    }
}

/// The caller reads the optional environment path once, before GUI creation.
/// Logger installation remains process-wide startup work, never a test seam.
pub(crate) fn install(ordinary: env_logger::Logger, path: Option<PathBuf>) -> Guard {
    let (logger, guard, unavailable) = prepare(ordinary, path);
    let maximum = logger.maximum();
    log::set_boxed_logger(Box::new(logger)).expect("the GUI logger is installed once");
    log::set_max_level(maximum);
    if unavailable {
        // Do not disclose the supplied pathname or OS error text in our events.
        log::warn!("Recorder stage diagnostics could not start; the GUI will continue");
    }
    guard
}

fn prepare(ordinary: env_logger::Logger, path: Option<PathBuf>) -> (StageLogger, Guard, bool) {
    let mut unavailable = false;
    let opened = path.and_then(|path| match writer::open(&path) {
        Ok(opened) => Some(opened),
        Err(_) => {
            unavailable = true;
            None
        }
    });
    let (sink, guard) = match opened {
        Some((sink, guard)) => (Some(sink), Some(guard)),
        None => (None, None),
    };
    (StageLogger { ordinary, sink }, Guard(guard), unavailable)
}

struct StageLogger {
    ordinary: env_logger::Logger,
    sink: Option<Producer>,
}

impl StageLogger {
    fn maximum(&self) -> LevelFilter {
        if self.sink.is_some() {
            self.ordinary.filter().max(LevelFilter::Info)
        } else {
            self.ordinary.filter()
        }
    }
}

impl Log for StageLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        self.ordinary.enabled(metadata)
            || (self.sink.is_some() && format::accepts(metadata.level(), metadata.target()))
    }

    fn log(&self, record: &Record<'_>) {
        if let Some(sink) = &self.sink
            && let Some(line) = StageLine::from_record(record)
        {
            sink.offer(line);
        }
        // Retain the existing stderr formatting, filtering and destination.
        // The optional file sink never receives those ordinary diagnostics.
        self.ordinary.log(record);
    }

    fn flush(&self) {
        self.ordinary.flush();
        // File output belongs exclusively to its worker; flush never waits here.
    }
}

#[cfg(test)]
mod tests;
