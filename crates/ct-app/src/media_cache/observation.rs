//! Per-cache test rendezvous at actual ownership boundaries, never global hooks.
use super::{MediaCache, transaction::Stage};
use std::io;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    PruneQueued(u64),
    PruneLocked(u64),
    PruneFinished(u64),
    RevisionPublished,
    InvalidHit,
    LocalWait(Stage),
    Acquired(Stage),
    Rejected(Stage, io::ErrorKind),
}

pub(crate) type Observer = Arc<dyn Fn(Event) + Send + Sync>;

impl MediaCache {
    pub(crate) fn observe(&self, event: Event) {
        let observer = self.observer.lock().unwrap().clone();
        if let Some(observer) = observer {
            observer(event);
        }
    }

    pub(crate) fn set_observer(&self, observer: Observer) {
        *self.observer.lock().unwrap() = Some(observer);
    }

    pub(crate) fn local_available(&self) -> bool {
        self.writes.try_lock().is_ok()
    }
}
