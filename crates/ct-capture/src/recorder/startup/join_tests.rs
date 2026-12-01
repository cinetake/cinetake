//! Supplementary held cleanup distinguishes Join from a Stop-only request.
//! The primary regressions separately exercise the real recording worker.

use super::*;
use std::sync::{atomic::Ordering, mpsc};
use std::thread::ThreadId;
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
// A bounded absence observation, not a native or scheduling-time guarantee.
const RETURN_WATCHDOG: Duration = Duration::from_millis(500);
const FAILURE: &str = "original auxiliary failure while encoder cleanup is held";

#[derive(Debug, PartialEq, Eq)]
enum Event {
    CleanupHeld,
    StartupReturned,
}

struct Release {
    stop: Arc<AtomicBool>,
    sender: Option<mpsc::Sender<()>>,
}

impl Drop for Release {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(sender) = self.sender.take() {
            let _ = sender.send(());
        }
    }
}

struct HeldCleanup {
    events: mpsc::Sender<Event>,
    release: mpsc::Receiver<()>,
    ended: mpsc::Sender<(ThreadId, ThreadId)>,
    created_on: ThreadId,
}

impl Drop for HeldCleanup {
    fn drop(&mut self) {
        let _ = self.events.send(Event::CleanupHeld);
        let _ = self.release.recv_timeout(WAIT * 2);
        let _ = self
            .ended
            .send((self.created_on, std::thread::current().id()));
    }
}

#[test]
fn startup_unwind_waits_until_the_owned_encoder_cleanup_has_completed() {
    let caller = std::thread::current().id();
    let clock = RecordingClock::start();
    clock.pause();
    let stop = Arc::new(AtomicBool::new(false));
    let (event_tx, events) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (ended_tx, ended) = mpsc::channel();
    let (result_tx, result_rx) = mpsc::channel();
    // Installed before starting either thread: every test unwind requests Stop
    // and releases the synthetic cleanup, including a failed baseline.
    let release = Release {
        stop: stop.clone(),
        sender: Some(release_tx),
    };
    let worker_stop = stop.clone();
    let worker_events = event_tx.clone();
    let encoder = std::thread::spawn(move || {
        let _cleanup = HeldCleanup {
            events: worker_events,
            release: release_rx,
            ended: ended_tx,
            created_on: std::thread::current().id(),
        };
        while !worker_stop.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(0)
    });
    let startup = std::thread::spawn(move || {
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            assemble::<()>(clock, stop, encoder, |_| std::panic::panic_any(FAILURE));
        }));
        let original = match caught {
            Err(payload) => payload.downcast_ref::<&'static str>().copied(),
            Ok(()) => None,
        };
        let _ = result_tx.send(original);
        let _ = event_tx.send(Event::StartupReturned);
    });

    let first = events.recv_timeout(WAIT);
    let while_held = if matches!(first, Ok(Event::CleanupHeld)) {
        Some(events.recv_timeout(RETURN_WATCHDOG))
    } else {
        None
    };
    // All failure diagnostics are deferred until both generated threads have
    // been released and the startup thread (which normally joins its encoder)
    // has ended. A bypassed guard may have detached the encoder; ended still
    // proves completion of its held cleanup, not an OS JoinHandle join.
    drop(release);
    let cleanup = ended.recv_timeout(WAIT);
    let startup_result = startup.join();
    let original = result_rx.recv_timeout(WAIT);

    startup_result.expect("generated startup thread finished after release");
    let (created_on, dropped_on) = cleanup.expect("owned encoder cleanup completed");
    assert_eq!(created_on, dropped_on);
    assert_ne!(dropped_on, caller);
    assert_eq!(original.unwrap(), Some(FAILURE));
    assert_eq!(
        first.unwrap(),
        Event::CleanupHeld,
        "startup escaped before owned cleanup began"
    );
    assert!(
        matches!(while_held, Some(Err(mpsc::RecvTimeoutError::Timeout))),
        "startup returned while encoder cleanup was held: {while_held:?}"
    );
}
