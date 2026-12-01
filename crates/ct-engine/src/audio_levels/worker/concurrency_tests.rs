//! Barrier tests exercise the actual long-lived worker and its real mailbox.

use super::*;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

mod envelope;
mod failures;
pub(super) mod fixture;
mod source;
mod spectrum;
use fixture::{Action, Event, Gate, Harness, Outcome, Plan, peak, project, time};

#[test]
fn time_changes_keep_history_and_only_the_latest_replacement_is_adopted() {
    for outcome in [Outcome::Complete, Outcome::Error, Outcome::Panic] {
        let first = Arc::new(Gate::default());
        let old = Arc::new(Gate::default());
        let latest = Arc::new(Gate::default());
        let h = Harness::new(
            1,
            [
                (
                    1,
                    Plan::new([
                        Action::held(&first, Outcome::Complete),
                        Action::held(&old, outcome),
                    ]),
                ),
                (3, Plan::new([Action::held(&latest, Outcome::Complete)])),
            ],
            vec![first.clone(), old.clone(), latest.clone()],
        );
        let requested = h.worker().request(time(100), 0);
        let entered = h.observer.until(|events| {
            events
                .iter()
                .any(|e| matches!(e, Event::Entered(1, 0, 100)))
        });
        let mut updates_ok = true;
        for count in [200, 150, 220, 20, 80] {
            updates_ok &= h.worker().request(time(count), 0).is_ok();
        }
        first.release();
        let prefix = h
            .observer
            .lookup_until(h.worker(), time(100), |v| matches!(v, Lookup::Ready(_)));
        let forward = h.worker().request(time(120), 0);
        let continued = h.observer.until(|events| {
            events
                .iter()
                .any(|e| matches!(e, Event::Entered(1, 100, 120)))
        });
        let replace2 = h.worker().replace(project(2));
        let replace3 = h.worker().replace(project(3));
        let newest_request = h.worker().request(time(40), 0);
        let invalidated = h.worker().lookup(time(100));
        old.release();
        let latest_entered = h
            .observer
            .until(|events| events.iter().any(|e| matches!(e, Event::Entered(3, 0, 40))));
        let during_latest = h.worker().lookup(time(40));
        latest.release();
        let final_peak = h
            .observer
            .lookup_until(h.worker(), time(40), |v| matches!(v, Lookup::Ready(_)));
        let (events, timed_out, max_active) = h.finish();

        assert!(!timed_out && entered && continued && latest_entered);
        assert!(requested.is_ok() && forward.is_ok() && updates_ok);
        assert!(replace2.is_ok() && replace3.is_ok() && newest_request.is_ok());
        assert_eq!(prefix, Lookup::Ready(peak(1, 100)));
        assert_eq!(invalidated, Lookup::Pending);
        assert_eq!(
            during_latest,
            Lookup::Pending,
            "old {outcome:?} polluted new generation"
        );
        assert_eq!(final_peak, Lookup::Ready(peak(3, 40)));
        assert_eq!(max_active, 1, "replacement overlapped evaluator ownership");
        let born: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                Event::Created(id, thread) => Some((*id, *thread)),
                _ => None,
            })
            .collect();
        assert_eq!(born.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(born[0].1, born[1].1, "replacement spawned a second worker");
        assert!(
            events.iter().any(|e| matches!(e, Event::Checked(1, false))),
            "time changes cancelled the active prefix"
        );
        let old_drop = events
            .iter()
            .position(|e| matches!(e, Event::Dropped(1)))
            .unwrap();
        let new_born = events
            .iter()
            .position(|e| matches!(e, Event::Created(3, _)))
            .unwrap();
        assert!(old_drop < new_born, "new ownership preceded old cleanup");
    }
}

#[test]
fn owner_drop_returns_while_evaluator_cleanup_is_held_on_the_worker() {
    let cleanup = Arc::new(Gate::default());
    let mut plan = Plan::new([Action::immediate(Outcome::Complete)]);
    plan.drop_gate = Some(cleanup.clone());
    let mut h = Harness::new(1, [(1, plan)], vec![cleanup.clone()]);
    let requested = h.worker().request(time(20), 0);
    let ready = h
        .observer
        .lookup_until(h.worker(), time(20), |v| matches!(v, Lookup::Ready(_)));
    let completed_before_drop = h.observer.completed_until(h.worker(), 20);
    let owner = h.owner.take().unwrap();
    let (returned_tx, returned_rx) = mpsc::channel();
    let caller = thread::spawn(move || {
        let id = thread::current().id();
        drop(owner);
        let _ = returned_tx.send(id);
    });
    let dropping = h
        .observer
        .until(|events| events.iter().any(|e| matches!(e, Event::Dropping(1, _))));
    // This is a bounded scheduling watchdog, not a native shutdown deadline.
    let returned_before_release = returned_rx.recv_timeout(Duration::from_millis(500));
    h.release_and_stop();
    let joined_caller = caller.join();
    let (events, timed_out, max_active) = h.finish();

    assert!(requested.is_ok() && dropping && !timed_out && joined_caller.is_ok());
    assert!(matches!(ready, Lookup::Ready(_)));
    assert_eq!(completed_before_drop, 20);
    let caller_id = returned_before_release.expect("owner Drop waited for held evaluator cleanup");
    let born = events
        .iter()
        .find_map(|e| match e {
            Event::Created(1, id) => Some(*id),
            _ => None,
        })
        .unwrap();
    let drop_thread = events
        .iter()
        .find_map(|e| match e {
            Event::Dropping(1, id) => Some(*id),
            _ => None,
        })
        .unwrap();
    assert_eq!(born, drop_thread);
    assert_ne!(caller_id, drop_thread);
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::Dropped(1)))
            .count(),
        1
    );
    assert_eq!(max_active, 1);
}

#[test]
fn explicit_stop_retires_filled_pages_before_the_ui_owner_is_dropped() {
    let mut h = Harness::new(1, [(1, Plan::new([]))], vec![]);
    let request = h.worker().request(time(100), 0);
    let ready = h
        .observer
        .lookup_until(h.worker(), time(100), |v| matches!(v, Lookup::Ready(_)));
    let completed_before_stop = h.observer.completed_until(h.worker(), 100);
    let joined = h.join_stopped_while_owner_lives();
    let retained = {
        let state = h.worker().shared.lock();
        (
            state.view.is_some(),
            state.retired.is_some(),
            state.pending.is_some(),
        )
    };
    let finished = h.worker().is_finished();
    let (events, timed_out, _) = h.finish();

    assert!(request.is_ok() && joined && finished && !timed_out);
    assert!(matches!(ready, Lookup::Ready(_)));
    assert_eq!(completed_before_stop, 100);
    assert_eq!(
        retained,
        (false, false, false),
        "UI owner retained the filled mirror after worker exit"
    );
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::Dropped(1)))
            .count(),
        1
    );
}
