//! Supplementary assembly error precedence; the primary tests use a real mux worker.

use super::*;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(5);
const AUXILIARY: &str = "the original auxiliary startup panic";
const SECONDARY: &str = "secondary encoder failure during startup cleanup";
const READY: &str = "the original encoder readiness error";

struct Ended(mpsc::Sender<()>);
impl Drop for Ended {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

struct Rescue {
    stop: Arc<AtomicBool>,
    ended: mpsc::Receiver<()>,
    observed: bool,
}

impl Rescue {
    fn before_rescue(&mut self) -> bool {
        self.observed = self.ended.try_recv().is_ok();
        self.observed
    }

    fn finish(&mut self) -> bool {
        self.stop.store(true, Ordering::Release);
        if !self.observed {
            self.observed = self.ended.recv_timeout(WAIT).is_ok();
        }
        self.observed
    }
}

impl Drop for Rescue {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

#[test]
fn an_encoder_error_cannot_replace_the_original_auxiliary_panic() {
    error_precedence(false);
}

#[test]
fn an_encoder_panic_cannot_replace_the_original_auxiliary_panic() {
    error_precedence(true);
}

fn error_precedence(panics: bool) {
    let clock = RecordingClock::start();
    clock.pause();
    let stop = Arc::new(AtomicBool::new(false));
    let (entered_tx, entered) = mpsc::channel();
    let (ended_tx, ended) = mpsc::channel();
    let mut rescue = Rescue {
        stop: stop.clone(),
        ended,
        observed: false,
    };
    let worker_stop = stop.clone();
    let encoder = std::thread::spawn(move || {
        let _ended = Ended(ended_tx);
        let _ = entered_tx.send(());
        let deadline = Instant::now() + WAIT * 2;
        while !worker_stop.load(Ordering::Acquire) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
        }
        if panics {
            std::panic::panic_any(SECONDARY);
        }
        Err(RecorderError::Capture(SECONDARY.to_owned()))
    });
    let started = entered.recv_timeout(WAIT);
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        assemble::<()>(clock, stop.clone(), encoder, |_| {
            std::panic::panic_any(AUXILIARY)
        });
    }));
    let stopped_before_rescue = stop.load(Ordering::Acquire);
    let ended_before_rescue = rescue.before_rescue();
    let ended_after_rescue = rescue.finish();
    // Complete rescue before checking the original/secondary outcome precedence.
    started.expect("the synthetic encoder entered before the auxiliary failure");
    assert!(
        ended_after_rescue,
        "the synthetic encoder did not complete cleanup"
    );
    let panic = caught.expect_err("the original auxiliary panic must propagate");
    assert_eq!(panic.downcast_ref::<&str>().copied(), Some(AUXILIARY));
    assert!(stopped_before_rescue);
    assert!(
        ended_before_rescue,
        "encoder cleanup happened only during test rescue"
    );
}

#[test]
fn explicit_ready_error_join_preserves_the_original_error_and_disarms_the_owner() {
    let clock = RecordingClock::start();
    clock.pause();
    let stop = Arc::new(AtomicBool::new(false));
    let (ready_tx, ready) = mpsc::channel();
    let (ended_tx, ended) = mpsc::channel();
    let encoder = std::thread::spawn(move || {
        let _ended = Ended(ended_tx);
        let _ = ready_tx.send(Err::<(), _>(READY.to_owned()));
        Err(RecorderError::Capture(SECONDARY.to_owned()))
    });
    let result = assemble(clock.clone(), stop.clone(), encoder, |encoder| {
        let original = ready
            .recv_timeout(WAIT)
            .expect("readiness response")
            .expect_err("the generated encoder intentionally cannot initialize");
        let joined = encoder
            .take()
            .expect("one explicit readiness-error owner")
            .join();
        assert!(matches!(joined, Ok(Err(RecorderError::Capture(ref cause))) if cause == SECONDARY));
        Err::<(), _>(RecorderError::Capture(original))
    });
    assert!(matches!(result, Err(RecorderError::Capture(ref cause)) if cause == READY));
    assert!(
        ended.try_recv().is_ok(),
        "explicit join completed before returning the error"
    );
    assert!(
        !stop.load(Ordering::Acquire),
        "disarmed owner must not request Stop again"
    );
    clock.resume();
    assert!(
        !clock.is_paused(),
        "disarmed owner must not freeze the clock"
    );
}
