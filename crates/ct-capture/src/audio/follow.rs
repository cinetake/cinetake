//! A capture of the system default endpoint follows a new default device.
//!
//! WASAPI keeps a stream bound to the endpoint it was opened on. When the default
//! changes, CPAL reports `StreamInvalidated` while a replacement default exists
//! (`DeviceNotAvailable` when none does), and reading the capture buffer of a
//! removed endpoint reports `DeviceNotAvailable` as well, possibly first. Instead of
//! failing the source, the stream is replaced by one on the current default,
//! feeding the same queue; the recorded track keeps its rate and the switch becomes
//! a short silence. Only when no default can be opened does the source fail.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, unbounded};

use super::{AudioCaptureError, AudioHealth};

/// A native stream the follower owns: built first, started once it may send.
pub(crate) trait Capture: Send + 'static {
    fn play(&self) -> Result<(), AudioCaptureError>;
}

#[cfg(windows)]
impl Capture for cpal::Stream {
    fn play(&self) -> Result<(), AudioCaptureError> {
        cpal::traits::StreamTrait::play(self).map_err(|e| AudioCaptureError::Device(e.to_string()))
    }
}

/// Reopens beyond this many within [`REOPEN_WINDOW`] fail the source: an endpoint
/// that keeps invalidating its streams cannot record reliably.
const MAX_REOPENS: usize = 5;
const REOPEN_WINDOW: Duration = Duration::from_secs(10);

enum Signal {
    Reopen(u64),
    Close,
}

/// Held by one stream's error callback. It asks to replace exactly that stream, so
/// a late report from an already replaced stream changes nothing. Clones share
/// whether that request was made.
#[derive(Clone)]
pub(crate) struct Rerouter {
    signals: Sender<Signal>,
    generation: u64,
    requested: Arc<AtomicBool>,
}

impl Rerouter {
    fn new(signals: Sender<Signal>, generation: u64) -> Self {
        Self {
            signals,
            generation,
            requested: Arc::default(),
        }
    }

    /// Asks once to replace this stream. Never blocks (it runs on the audio
    /// thread). True while the follower handles the replacement, which fails the
    /// source itself when no default can be opened; false once nothing follows any
    /// more, and the caller then treats the error as a failure of the source.
    pub(crate) fn request(&self) -> bool {
        if self.pending() {
            return true;
        }
        let sent = self.signals.send(Signal::Reopen(self.generation)).is_ok();
        if sent {
            self.requested.store(true, Ordering::Release);
        }
        sent
    }

    /// Whether this stream already asked to be replaced. A dying endpoint reports
    /// more than one error; after the request they all belong to the replacement.
    pub(crate) fn pending(&self) -> bool {
        self.requested.load(Ordering::Acquire)
    }
}

/// Owns the current stream on its own thread, where replacing and closing happen:
/// a stream must never be dropped from inside its own callback.
pub(crate) struct Follower {
    signals: Sender<Signal>,
    thread: Option<JoinHandle<()>>,
}

impl Follower {
    /// Builds and starts the first stream on the calling thread, so a startup error
    /// reaches the caller unchanged. Later streams are built by the same `open`.
    pub(crate) fn start<S: Capture>(
        health: AudioHealth,
        mut open: impl FnMut(Rerouter) -> Result<S, AudioCaptureError> + Send + 'static,
    ) -> Result<Self, AudioCaptureError> {
        let (signals, requests) = unbounded();
        let first = open(Rerouter::new(signals.clone(), 0))?;
        first.play()?;
        let own = signals.clone();
        let thread = std::thread::Builder::new()
            .name("audio-follower".into())
            .spawn(move || follow(first, &requests, &own, &health, &mut open))
            .map_err(|e| AudioCaptureError::Device(e.to_string()))?;
        Ok(Self {
            signals,
            thread: Some(thread),
        })
    }
}

impl Drop for Follower {
    /// Returns after the current stream was closed and joined.
    fn drop(&mut self) {
        let _ = self.signals.send(Signal::Close);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn follow<S: Capture>(
    first: S,
    requests: &Receiver<Signal>,
    signals: &Sender<Signal>,
    health: &AudioHealth,
    open: &mut impl FnMut(Rerouter) -> Result<S, AudioCaptureError>,
) {
    let mut current = Some(first);
    let mut generation = 0;
    let mut recent = VecDeque::new();
    for signal in requests.iter() {
        match signal {
            Signal::Close => break,
            Signal::Reopen(from) if from != generation || current.is_none() => continue,
            Signal::Reopen(_) if health.is_closing() => continue,
            Signal::Reopen(_) => {}
        }
        let now = Instant::now();
        recent.retain(|at: &Instant| now.duration_since(*at) < REOPEN_WINDOW);
        if recent.len() >= MAX_REOPENS {
            health.report(AudioCaptureError::Device(
                "the default audio device keeps changing".into(),
            ));
            continue;
        }
        recent.push_back(now);
        let next = generation + 1;
        let replacement = open(Rerouter::new(signals.clone(), next));
        match replacement {
            Ok(stream) => {
                // Close the former endpoint's stream before the new one sends, so
                // two devices never interleave blocks in the same queue.
                drop(current.take());
                generation = next;
                match stream.play() {
                    Ok(()) => {
                        log::info!("audio capture follows the new default device");
                        current = Some(stream);
                    }
                    Err(error) => health.report(error),
                }
            }
            Err(error) => {
                log::error!("reopening audio on the new default device failed: {error}");
                health.report(error);
            }
        }
    }
    drop(current);
}

#[cfg(test)]
#[path = "follow/tests.rs"]
mod tests;
