use super::*;
use std::io;

/// Model a launcher that rejects and drops its unstarted worker closure.
/// This does not assert anything about Win32 queue or native hook readiness.
fn refused<T>(worker: impl FnOnce() -> T, error: io::Error) -> io::Result<T> {
    drop(worker);
    Err(error)
}

#[test]
fn a_refused_worker_does_not_leave_a_sender_in_an_empty_slot() {
    let slot = HookSink::new(None);
    let (tx, rx) = unbounded();
    let calls = AtomicUsize::new(0);
    let drops = Arc::new(AtomicUsize::new(0));
    let owned = Owned(drops.clone());
    let worker = prepare(&slot, tx, true, || {
        calls.fetch_add(1, Ordering::SeqCst);
        owned
    });
    let error = io::Error::from_raw_os_error(1729);
    let outcome = refused(worker, error);
    assert!(matches!(outcome, Err(ref error) if error.raw_os_error() == Some(1729)));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    assert!(slot.lock().expect("local routing").is_none());
    assert!(matches!(rx.try_recv(), Err(TryRecvError::Disconnected)));
}

#[test]
fn a_refused_replacement_preserves_the_exact_prior_channel_policy_and_error() {
    for old_keys in [false, true] {
        let (old_tx, old_rx) = unbounded();
        let witness = old_tx.clone();
        let slot = HookSink::new(Some((old_tx, old_keys)));
        let (new_tx, new_rx) = unbounded();
        let worker = prepare(&slot, new_tx, !old_keys, || ());
        let error = io::Error::other("original synthetic spawn error");
        let identity = error.get_ref().expect("boxed error") as *const _;
        let returned = refused(worker, error).expect_err("deliberately refused worker");
        assert!(std::ptr::eq(
            returned.get_ref().expect("original error"),
            identity
        ));
        {
            let guard = slot.lock().expect("local routing");
            let (published, policy) = guard.as_ref().expect("prior routing remains");
            assert!(
                published.same_channel(&witness),
                "replacement changed the prior channel"
            );
            assert_eq!(*policy, old_keys);
            published
                .send(event())
                .expect("prior receiver remains alive");
        }
        assert!(
            matches!(old_rx.try_recv(), Ok(InputEvent::Key { keys, .. }) if keys == "generated")
        );
        assert!(matches!(new_rx.try_recv(), Err(TryRecvError::Disconnected)));
    }
}

#[test]
fn unwind_before_worker_entry_does_not_publish_routing() {
    const FAILURE: &str = "launcher unwound before running the prepared worker";
    let slot = HookSink::new(None);
    let (tx, rx) = unbounded();
    let calls = AtomicUsize::new(0);
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _worker = prepare(&slot, tx, true, || {
            calls.fetch_add(1, Ordering::SeqCst);
        });
        std::panic::panic_any(FAILURE);
    }));
    let panic = outcome.expect_err("the synthetic launcher panicked");
    assert_eq!(panic.downcast_ref::<&str>().copied(), Some(FAILURE));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(slot.lock().expect("local routing").is_none());
    assert!(matches!(rx.try_recv(), Err(TryRecvError::Disconnected)));
}
