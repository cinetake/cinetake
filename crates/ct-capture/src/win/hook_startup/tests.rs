//! Local routing state only: no global slot, Win32 API, hook or input device.

use super::*;
use crossbeam_channel::{TryRecvError, unbounded};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

mod failures;

struct Owned(Arc<AtomicUsize>);

impl Drop for Owned {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

fn event() -> InputEvent {
    InputEvent::Key {
        at: std::time::Instant::now(),
        keys: "generated".to_owned(),
    }
}

fn successful_entry(keys: bool) {
    let slot = HookSink::new(None);
    let (tx, rx) = unbounded();
    let witness = tx.clone();
    let drops = Arc::new(AtomicUsize::new(0));
    let owned = Owned(drops.clone());
    let observed = &slot;
    let worker = prepare(&slot, tx, keys, move || {
        // The real body installs hooks here: publication must already be complete,
        // and must not retain the mutex while that body runs.
        let guard = observed
            .try_lock()
            .expect("worker body can acquire routing");
        let (published, policy) = guard.as_ref().expect("routing precedes hook work");
        assert!(published.same_channel(&witness));
        assert_eq!(*policy, keys);
        published
            .send(event())
            .expect("local receiver remains alive");
        owned
    });
    let returned = worker();
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    assert!(matches!(rx.try_recv(), Ok(InputEvent::Key { keys, .. }) if keys == "generated"));
    drop(returned);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
}

#[test]
fn worker_entry_publishes_the_exact_channel_with_keys_disabled() {
    successful_entry(false);
}

#[test]
fn worker_entry_publishes_the_exact_channel_with_keys_enabled() {
    successful_entry(true);
}

#[test]
fn poisoned_routing_retains_the_existing_best_effort_worker_policy() {
    let slot = HookSink::new(None);
    let poisoned = std::panic::catch_unwind(|| {
        let _guard = slot.lock().expect("fresh local mutex");
        std::panic::panic_any("poison only this local routing slot");
    });
    assert!(poisoned.is_err());
    let (tx, rx) = unbounded();
    let calls = AtomicUsize::new(0);
    let value = prepare(&slot, tx, false, || {
        assert!(matches!(rx.try_recv(), Err(TryRecvError::Disconnected)));
        calls.fetch_add(1, Ordering::SeqCst);
        42
    })();
    assert_eq!(value, 42);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(slot.is_poisoned());
    assert!(matches!(rx.try_recv(), Err(TryRecvError::Disconnected)));
}
