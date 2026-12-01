//! The actual startup assembly boundary with a generated, healthy mux worker.

use super::*;
use crate::RecordingClock;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

mod checkpoint_lock;
mod fixture;
mod returned_error;
use fixture::Running;

const INJECTED_FAILURE: &str = "injected failure after real encoder readiness";

#[test]
fn a_first_auxiliary_panic_closes_the_started_encoder_before_unwind_returns() {
    interrupted(false);
}

#[test]
fn a_later_auxiliary_panic_closes_the_started_encoder_after_owned_auxiliary_drop() {
    interrupted(true);
}

struct Auxiliary(Arc<AtomicUsize>);
impl Drop for Auxiliary {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

fn interrupted(after_auxiliary: bool) {
    let mut running = Running::new(if after_auxiliary {
        "late-cursor"
    } else {
        "late-hooks"
    });
    let drops = Arc::new(AtomicUsize::new(0));
    let auxiliary_drops = drops.clone();
    let encoder = running.encoder.take().unwrap();
    let clock = running.clock.clone();
    let stop = running.stop.clone();
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        assemble::<()>(clock, stop, encoder, |_| {
            let _auxiliary = after_auxiliary.then(|| Auxiliary(auxiliary_drops));
            std::panic::panic_any(INJECTED_FAILURE);
        });
    }));
    // The repaired owner must have joined before catch_unwind returns. Inspect
    // that boundary before rescue can make an orphaned baseline appear correct.
    let before = running.snapshot();
    let rescued = running.rescue();
    let panic = outcome.expect_err("the injected auxiliary failure must propagate");
    assert_eq!(
        panic.downcast_ref::<&str>().copied(),
        Some(INJECTED_FAILURE)
    );
    assert_eq!(drops.load(Ordering::SeqCst), usize::from(after_auxiliary));
    assert_eq!(
        rescued,
        Ok(0),
        "the generated worker must remain otherwise healthy"
    );
    assert_eq!(
        before.terminal,
        Some(Ok(0)),
        "terminal cleanup happened only after test rescue"
    );
    assert!(
        !before.cursor_retained,
        "startup failure retained its cursor writer"
    );
    assert!(
        !before.lease_held,
        "startup failure retained its active recovery lease"
    );
    assert!(before.stopping);
    running.clean();
}

#[test]
fn successful_encoder_handoff_keeps_the_real_worker_alive_until_normal_stop() {
    let mut running = Running::new("transfer");
    let handle = running.encoder.take().unwrap();
    let handle = assemble(
        running.clock.clone(),
        running.stop.clone(),
        handle,
        |encoder| encoder.take().expect("one successful transfer"),
    );
    running.encoder = Some(handle);
    let before = running.snapshot();
    let stopped = running.rescue();
    assert_eq!(stopped, Ok(0));
    assert!(before.terminal.is_none());
    assert!(before.cursor_retained && before.lease_held);
    assert!(
        !before.stopping,
        "assembly owner stopped its transferred encoder"
    );
    running.clean();
}
