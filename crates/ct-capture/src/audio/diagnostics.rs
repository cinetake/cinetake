//! Content-free stream-lifetime counters. These describe callback decisions, not
//! audible defects, recording-only time, mux silence, or discarded output samples.
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AudioSnapshot {
    pub sample_rate: u32,
    pub callbacks: u64,
    pub callback_frames: u64,
    pub queue_dropped_frames: u64,
    pub provisional_origins: u64,
    pub chain_starts: u64,
    pub chain_restarts: u64,
}

struct Counters {
    #[cfg(any(windows, test))]
    sample_rate: u32,
    callbacks: AtomicU64,
    callback_frames: AtomicU64,
    #[cfg(any(windows, test))]
    dropped: Arc<AtomicU64>,
    provisional_origins: AtomicU64,
    chain_starts: AtomicU64,
    chain_restarts: AtomicU64,
}

/// Allocate once before starting the stream; updates perform no allocation,
/// formatting, logging or locking. Snapshot fields may be read independently
/// while callbacks run. After a source close joins its callback, no later callback
/// update remains; platform adapters must establish that boundary themselves.
#[derive(Clone)]
pub(crate) struct AudioDiagnostics(Arc<Counters>);

impl AudioDiagnostics {
    pub(crate) fn new(_sample_rate: u32, _dropped: Arc<AtomicU64>) -> Self {
        Self(Arc::new(Counters {
            #[cfg(any(windows, test))]
            sample_rate: _sample_rate,
            callbacks: AtomicU64::new(0),
            callback_frames: AtomicU64::new(0),
            #[cfg(any(windows, test))]
            dropped: _dropped,
            provisional_origins: AtomicU64::new(0),
            chain_starts: AtomicU64::new(0),
            chain_restarts: AtomicU64::new(0),
        }))
    }

    #[cfg(any(windows, test))]
    pub(crate) fn snapshot(&self) -> AudioSnapshot {
        AudioSnapshot {
            sample_rate: self.0.sample_rate,
            callbacks: self.0.callbacks.load(Ordering::Relaxed),
            callback_frames: self.0.callback_frames.load(Ordering::Relaxed),
            queue_dropped_frames: self.0.dropped.load(Ordering::Relaxed),
            provisional_origins: self.0.provisional_origins.load(Ordering::Relaxed),
            chain_starts: self.0.chain_starts.load(Ordering::Relaxed),
            chain_restarts: self.0.chain_restarts.load(Ordering::Relaxed),
        }
    }

    /// Native frames per channel, including startup and paused callbacks.
    pub(crate) fn callback(&self, frames: usize) {
        increment(&self.0.callbacks, 1);
        increment(
            &self.0.callback_frames,
            u64::try_from(frames).unwrap_or(u64::MAX),
        );
    }

    pub(crate) fn provisional_origin(&self) {
        increment(&self.0.provisional_origins, 1);
    }

    pub(crate) fn chain_started(&self) {
        increment(&self.0.chain_starts, 1);
    }

    pub(crate) fn chain_restarted(&self) {
        increment(&self.0.chain_restarts, 1);
    }
}

// Existing synthetic timestamp controls do not need a configured source rate.
// Production constructs the shared handle with the selected native sample rate.
#[cfg(test)]
impl Default for AudioDiagnostics {
    fn default() -> Self {
        Self::new(0, Arc::new(AtomicU64::new(0)))
    }
}

fn increment(counter: &AtomicU64, amount: u64) {
    let mut value = counter.load(Ordering::Relaxed);
    loop {
        match counter.compare_exchange_weak(
            value,
            value.saturating_add(amount),
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_) => return,
            Err(observed) => value = observed,
        }
    }
}

#[cfg(test)]
mod tests;
