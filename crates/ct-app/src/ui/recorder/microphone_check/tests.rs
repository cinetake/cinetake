use super::*;
use std::rc::Rc;
use std::sync::atomic::AtomicUsize;
use std::thread::ThreadId;
use std::time::Instant;

const DEADLINE: Duration = Duration::from_secs(5);

/// Both native acquisition and destruction can be held without a real device.
struct Held {
    opened: Receiver<(Option<String>, ThreadId)>,
    release_open: Sender<()>,
    closing: Receiver<ThreadId>,
    release_close: Sender<()>,
    reads: Arc<AtomicUsize>,
}

impl Drop for Held {
    fn drop(&mut self) {
        // A failed assertion must not leave detached test workers blocked.
        let _ = self.release_open.try_send(());
        let _ = self.release_close.try_send(());
    }
}

struct HeldMeter {
    closing: Sender<ThreadId>,
    release_close: Receiver<()>,
    reads: Arc<AtomicUsize>,
    // The source deliberately cannot cross threads, as on some native hosts.
    _worker_local: Rc<()>,
}

impl Meter for HeldMeter {
    fn take_peak(&mut self) -> f32 {
        self.reads.fetch_add(1, Ordering::Relaxed);
        0.5
    }
}

impl Drop for HeldMeter {
    fn drop(&mut self) {
        let _ = self.closing.send(thread::current().id());
        // Avoid a second panic during unwinding if a test itself has failed.
        let _ = self.release_close.recv_timeout(DEADLINE);
    }
}

fn held() -> (Controller, Held) {
    let (opened_tx, opened) = bounded(1);
    let (release_open, open_rx) = bounded(1);
    let (closing_tx, closing) = bounded(1);
    let (release_close, close_rx) = bounded(1);
    let reads = Arc::new(AtomicUsize::new(0));
    let worker_reads = Arc::clone(&reads);
    let controller = Controller::with_opener(move |selected| {
        opened_tx.send((selected, thread::current().id())).unwrap();
        open_rx.recv_timeout(DEADLINE).unwrap();
        Ok(Box::new(HeldMeter {
            closing: closing_tx.clone(),
            release_close: close_rx.clone(),
            reads: Arc::clone(&worker_reads),
            _worker_local: Rc::new(()),
        }))
    });
    (
        controller,
        Held {
            opened,
            release_open,
            closing,
            release_close,
            reads,
        },
    )
}

fn until(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + DEADLINE;
    while !ready() {
        assert!(
            Instant::now() < deadline,
            "microphone worker did not reach the expected state"
        );
        thread::yield_now();
    }
}

fn retire(controller: &mut Controller) {
    until(|| {
        controller.poll();
        !controller.has_worker()
    });
    assert!(!controller.is_busy());
}

#[test]
fn stop_revokes_a_late_open_and_keeps_ownership_through_native_drop() {
    let (mut controller, held) = held();
    let mut next = Controller::from_backend(Arc::clone(&controller.backend));
    assert!(!controller.is_busy());
    assert!(held.opened.try_recv().is_err());
    assert!(controller.start(Some("Chosen input".into())));
    let (selected, worker) = held.opened.recv_timeout(DEADLINE).unwrap();
    assert_eq!(selected.as_deref(), Some("Chosen input"));
    assert_ne!(worker, thread::current().id());
    assert!(!controller.start(None));
    controller.stop();
    controller.poll();
    assert_eq!(controller.status(), Status::Stopping);
    assert_eq!(controller.level(), 0.0);
    assert!(controller.has_worker());
    assert!(next.is_busy());
    assert!(!next.start(None));

    held.release_open.send(()).unwrap();
    assert_eq!(held.closing.recv_timeout(DEADLINE).unwrap(), worker);
    assert_eq!(held.reads.load(Ordering::Relaxed), 0);
    controller.poll();
    assert_eq!(controller.status(), Status::Stopping);
    assert!(controller.has_worker());
    assert!(!next.start(None));

    held.release_close.send(()).unwrap();
    retire(&mut controller);
    assert_eq!(controller.status(), Status::Idle);
    assert_eq!(controller.error(), None);
    assert!(!next.is_busy());
}

#[test]
fn dropping_dialog_does_not_wait_for_open_and_a_late_source_is_retired() {
    let (mut controller, held) = held();
    let mut next = Controller::from_backend(Arc::clone(&controller.backend));
    assert!(controller.start(None));
    let (_, worker) = held.opened.recv_timeout(DEADLINE).unwrap();
    drop(controller);
    assert!(next.is_busy());
    assert!(!next.start(None));
    held.release_open.send(()).unwrap();
    assert_eq!(held.closing.recv_timeout(DEADLINE).unwrap(), worker);
    assert_ne!(worker, thread::current().id());
    assert_eq!(held.reads.load(Ordering::Relaxed), 0);
    assert!(!next.start(None));
    held.release_close.send(()).unwrap();
    until(|| !next.is_busy());

    // A new owner can acquire the same backend only after actual retirement.
    assert!(next.start(Some("Replacement input".into())));
    assert_eq!(
        held.opened.recv_timeout(DEADLINE).unwrap().0.as_deref(),
        Some("Replacement input")
    );
    next.stop();
    held.release_open.send(()).unwrap();
    held.closing.recv_timeout(DEADLINE).unwrap();
    held.release_close.send(()).unwrap();
    retire(&mut next);
}

#[test]
fn failed_open_stays_failed_until_explicit_retry() {
    struct Quiet(Rc<()>);
    impl Meter for Quiet {
        fn take_peak(&mut self) -> f32 {
            assert_eq!(Rc::strong_count(&self.0), 1);
            0.25
        }
    }
    let attempts = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&attempts);
    let mut controller = Controller::with_opener(move |_| {
        if observed.fetch_add(1, Ordering::Relaxed) == 0 {
            Err("x".repeat(1024))
        } else {
            Ok(Box::new(Quiet(Rc::new(()))))
        }
    });
    assert_eq!(attempts.load(Ordering::Relaxed), 0);
    assert!(controller.start(None));
    retire(&mut controller);
    assert_eq!(controller.status(), Status::Failed);
    assert_eq!(controller.error(), Some("x".repeat(512).as_str()));
    controller.poll();
    assert_eq!(attempts.load(Ordering::Relaxed), 1);
    assert!(controller.start(None));
    until(|| {
        controller.poll();
        controller.status() == Status::Monitoring
    });
    assert_eq!(controller.level(), 0.25);
    assert_eq!(controller.error(), None);
    assert_eq!(attempts.load(Ordering::Relaxed), 2);
    controller.stop();
    assert_eq!(controller.level(), 0.0);
    retire(&mut controller);
    assert_eq!(controller.status(), Status::Idle);
}

#[test]
fn meter_levels_are_finite_and_bounded() {
    for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0] {
        assert_eq!(finite_level(invalid), 0.0);
    }
    assert_eq!(finite_level(2.0), 1.0);
    assert_eq!(finite_level(0.5), 0.5);
}
