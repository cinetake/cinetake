//! One cancellable hash job; replacement waits for actual thread retirement.
pub(super) use super::super::worker::source_identity::SourcePin;
use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread::JoinHandle;

pub(super) struct Job {
    pub stamp: authority::Stamp,
    cancelled: Arc<AtomicBool>,
    thread: Option<JoinHandle<Result<SourcePin, String>>>,
}
impl Job {
    pub fn spawn(stamp: authority::Stamp, ctx: &egui::Context) -> Result<Self, ()> {
        let expected = stamp.record.analysis.fingerprint.clone();
        Self::start(stamp, ctx, move |path, token| {
            let pin = SourcePin::open(path, token)?;
            if pin.fingerprint() != &expected {
                return Err("source fingerprint changed".into());
            }
            pin.verify(path, token)?;
            Ok(pin)
        })
    }
    pub(super) fn start(
        stamp: authority::Stamp,
        ctx: &egui::Context,
        operation: impl FnOnce(&std::path::Path, &AtomicBool) -> Result<SourcePin, String>
        + Send
        + 'static,
    ) -> Result<Self, ()> {
        let cancelled = Arc::new(AtomicBool::new(false));
        let token = cancelled.clone();
        let path = stamp.media.path.clone();
        let ctx = ctx.clone();
        let thread = std::thread::Builder::new()
            .name("transcript-source-verify".into())
            .spawn(move || {
                let result = operation(&path, &token).and_then(|pin| {
                    if token.load(Ordering::Acquire) {
                        Err("cancelled".into())
                    } else {
                        Ok(pin)
                    }
                });
                ctx.request_repaint();
                result
            })
            .map_err(|_| ())?;
        Ok(Self {
            stamp,
            cancelled,
            thread: Some(thread),
        })
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
    pub fn is_finished(&self) -> bool {
        self.thread
            .as_ref()
            .is_none_or(|thread| thread.is_finished())
    }
    pub fn finish(&mut self) -> Result<SourcePin, String> {
        debug_assert!(self.is_finished());
        self.thread
            .take()
            .ok_or("retired")?
            .join()
            .map_err(|_| "source worker failed")?
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel();
        if let Some(thread) = self.thread.take() {
            // Normal polling joins only finished work. Final application teardown
            // transfers the unfinished owner; never block UI Drop on file I/O.
            let _ = std::thread::Builder::new()
                .name("transcript-source-retire".into())
                .spawn(move || {
                    let _ = thread.join();
                });
        }
    }
}
