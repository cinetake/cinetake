use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
    mpsc,
};
use std::thread::JoinHandle;
use std::time::Duration;

/// A real owned callback thread. Close releases its final update and joins it.
/// Drop owns all cleanup even when an assertion elsewhere unwinds.
pub(super) struct Capture {
    counters: AudioDiagnostics,
    close: Option<mpsc::Sender<()>>,
    worker: Option<JoinHandle<()>>,
}

impl Capture {
    pub(super) fn new(rate: u32) -> Self {
        let dropped = Arc::new(AtomicU64::new(0));
        let counters = AudioDiagnostics::new(rate, dropped.clone());
        counters.callback(4);
        counters.chain_started();
        let last = counters.clone();
        let (close, closing) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            // A watchdog, not a native close/callback deadline.
            if closing.recv_timeout(Duration::from_secs(5)).is_ok() {
                last.callback(8);
                last.provisional_origin();
                last.chain_restarted();
                dropped.fetch_add(3, Ordering::Relaxed);
            }
        });
        Self {
            counters,
            close: Some(close),
            worker: Some(worker),
        }
    }

    pub(super) fn diagnostics(&self) -> AudioDiagnostics {
        self.counters.clone()
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        if let Some(close) = self.close.take() {
            let _ = close.send(());
        }
        if let Some(worker) = self.worker.take() {
            worker.join().expect("owned callback thread completed");
        }
    }
}

pub(super) struct Panicking {
    pub(super) counters: AudioDiagnostics,
}

impl Drop for Panicking {
    fn drop(&mut self) {
        self.counters.callback(2);
        std::panic::panic_any("owned source-close panic");
    }
}
