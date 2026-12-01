//! A worker owns every offered resource until the UI explicitly takes it.
//!
//! Notifications carry no resources. In particular, dropping a UI receiver must
//! never destroy an unadopted native recorder on that thread.

use std::sync::{Arc, Mutex, MutexGuard, mpsc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rejection {
    Cancelled,
    OwnerLost,
    Preserve,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Disposition {
    Pending,
    Accepted,
    Rejected(Rejection),
}

struct Slot<R> {
    disposition: Disposition,
    value: Option<R>,
}

/// The UI endpoint never owns the last slot reference while it contains a value.
pub(super) struct Offer<R> {
    shared: Arc<Mutex<Slot<R>>>,
    wake: mpsc::Sender<()>,
}

/// Keep this endpoint on the worker through publication, decision and cleanup.
pub(super) struct Owner<R> {
    shared: Arc<Mutex<Slot<R>>>,
    wake: mpsc::Receiver<()>,
}

pub(super) enum Outcome<R> {
    Accepted,
    Rejected { value: R, reason: Rejection },
}

pub(super) fn channel<R>() -> (Offer<R>, Owner<R>) {
    let shared = Arc::new(Mutex::new(Slot {
        disposition: Disposition::Pending,
        value: None,
    }));
    let (send, receive) = mpsc::channel();
    (
        Offer {
            shared: shared.clone(),
            wake: send,
        },
        Owner {
            shared,
            wake: receive,
        },
    )
}

fn lock<R>(shared: &Mutex<Slot<R>>) -> MutexGuard<'_, Slot<R>> {
    shared.lock().unwrap_or_else(|error| error.into_inner())
}

impl<R> Offer<R> {
    /// Cancellation and adoption use the same transition boundary. Once cancelled,
    /// even an already-published result cannot become the active recording.
    pub fn cancel(&self) {
        self.reject(Rejection::Cancelled);
    }

    pub fn preserve(&self) {
        self.reject(Rejection::Preserve);
    }

    fn reject(&self, reason: Rejection) {
        let mut slot = lock(&self.shared);
        if slot.disposition == Disposition::Pending {
            slot.disposition = Disposition::Rejected(reason);
        }
        drop(slot);
        let _ = self.wake.send(());
    }

    /// Only the active UI phase may call this, after processing cancellation.
    pub fn take(&self) -> Option<R> {
        let mut slot = lock(&self.shared);
        if slot.disposition != Disposition::Pending {
            return None;
        }
        let value = slot.value.take()?;
        slot.disposition = Disposition::Accepted;
        drop(slot);
        let _ = self.wake.send(());
        Some(value)
    }
}

impl<R> Drop for Offer<R> {
    fn drop(&mut self) {
        let mut slot = lock(&self.shared);
        if slot.disposition == Disposition::Pending {
            slot.disposition = Disposition::Rejected(Rejection::OwnerLost);
        }
        drop(slot);
        let _ = self.wake.send(());
    }
}

impl<R> Owner<R> {
    /// Before native opening, skip acquisition if the UI already declined it.
    pub fn rejection(&self) -> Option<Rejection> {
        match lock(&self.shared).disposition {
            Disposition::Rejected(reason) => Some(reason),
            _ => None,
        }
    }

    /// Publish exactly once, then retain this owner until wait returns. A separate
    /// status-only notification may tell the UI that the value is available.
    pub fn publish(&mut self, value: R) {
        let mut slot = lock(&self.shared);
        assert!(slot.value.is_none(), "a startup result is published once");
        assert_ne!(slot.disposition, Disposition::Accepted);
        slot.value = Some(value);
    }

    /// Call only after publish. Rejected native cleanup belongs to the caller,
    /// outside the slot lock and before sending a terminal status to the UI.
    pub fn wait(self) -> Outcome<R> {
        loop {
            {
                let mut slot = lock(&self.shared);
                match slot.disposition {
                    Disposition::Accepted => return Outcome::Accepted,
                    Disposition::Rejected(reason) => {
                        let value = slot.value.take().expect("publish precedes wait");
                        return Outcome::Rejected { value, reason };
                    }
                    Disposition::Pending => {}
                }
            }
            if self.wake.recv().is_err() {
                // Offer::drop normally made this transition before disconnecting.
                let mut slot = lock(&self.shared);
                if slot.disposition == Disposition::Pending {
                    slot.disposition = Disposition::Rejected(Rejection::OwnerLost);
                }
            }
        }
    }
}

impl<R> Drop for Owner<R> {
    fn drop(&mut self) {
        // Also runs on worker unwinding after publication. An Arc alone would be
        // insufficient: its last copy could otherwise outlive this worker on UI.
        let value = { lock(&self.shared).value.take() };
        drop(value);
    }
}

#[cfg(test)]
mod tests;
