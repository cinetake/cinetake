//! Adversarial completions ignore cooperative cancellation on purpose.

use crossbeam_channel::bounded;

use super::{tests::*, *};

#[test]
fn source_busy_remains_true_after_cancel_until_real_analyzer_cleanup() {
    let (entered, entries) = bounded(1);
    let (release, releases) = bounded(1);
    let (dropped, drops) = bounded(1);
    let harness = Harness::new(move |request, _| {
        let _native = DropNotice(dropped.clone());
        entered.send(()).unwrap();
        recv(&releases);
        Ok(report(request))
    });
    let ticket = harness.worker.request(request("held-busy")).unwrap();
    recv(&entries);
    assert!(harness.worker.is_busy());
    assert!(harness.worker.cancel(&ticket));
    assert!(matches!(harness.worker.status(&ticket), Status::Cancelled));
    assert!(harness.worker.is_busy());
    assert!(drops.is_empty());
    release.send(()).unwrap();
    recv(&drops);
    let end = std::time::Instant::now() + WAIT;
    while harness.worker.is_busy() {
        assert!(std::time::Instant::now() < end);
        std::thread::yield_now();
    }
    let lock = harness.worker.shared.lock();
    assert!(
        harness.worker.is_busy(),
        "try-lock contention is conservatively busy"
    );
    drop(lock);
    harness.stop();
}

#[test]
fn source_busy_pending_and_panic_paths_are_real_state_transitions() {
    let (start, starts) = bounded(1);
    let worker = Worker::start_using(
        Arc::new(|| {}),
        |_, _| panic!("injected analyzer panic"),
        move |work| {
            std::thread::Builder::new().spawn(move || {
                recv(&starts);
                work();
            })
        },
    )
    .unwrap();
    let ticket = worker.request(request("pending-busy")).unwrap();
    assert!(worker.is_busy());
    assert!(worker.cancel(&ticket));
    assert!(
        !worker.is_busy(),
        "removed pending data never acquired native ownership"
    );
    let next = worker.request(request("panic-busy")).unwrap();
    assert!(worker.is_busy());
    start.send(()).unwrap();
    assert!(matches!(settled(&worker, &next), Status::Failed(_)));
    let end = std::time::Instant::now() + WAIT;
    while worker.is_busy() {
        assert!(std::time::Instant::now() < end);
        std::thread::yield_now();
    }
    worker.stop();
}

#[test]
fn latest_replacement_wins_and_stale_tickets_cannot_cancel_or_publish() {
    for fail_first in [false, true] {
        let (entered, entries) = bounded(8);
        let (release, releases) = bounded(8);
        let harness = Harness::new(move |request, _| {
            entered.send(request.source.path.clone()).unwrap();
            recv(&releases);
            if fail_first && request.source.path == std::path::Path::new("first") {
                Err(AnalysisError::NoAudio)
            } else {
                Ok(report(request))
            }
        });
        let first = harness.worker.request(request("first")).unwrap();
        assert_eq!(recv(&entries), std::path::Path::new("first"));
        let skipped = harness.worker.request(request("skipped")).unwrap();
        let latest = harness.worker.request(request("latest")).unwrap();
        assert!(!harness.worker.cancel(&first));
        assert!(!harness.worker.cancel(&skipped));
        release.send(()).unwrap();
        assert_eq!(recv(&entries), std::path::Path::new("latest"));
        assert!(matches!(settled(&harness.worker, &first), Status::Stale));
        assert!(matches!(settled(&harness.worker, &skipped), Status::Stale));
        assert!(matches!(harness.worker.status(&latest), Status::Pending));
        assert!(harness.notices.is_empty(), "stale completion repainted");
        release.send(()).unwrap();
        recv(&harness.notices);
        let Status::Ready(report) = settled(&harness.worker, &latest) else {
            panic!("latest missing")
        };
        assert_eq!(report.source.path, std::path::Path::new("latest"));
        assert!(entries.is_empty(), "obsolete replacement was opened");
        harness.stop();
    }
}

#[test]
fn cancellation_removes_pending_replacement_before_it_can_open() {
    let (entered, entries) = bounded(8);
    let (release, releases) = bounded(8);
    let harness = Harness::new(move |request, _| {
        entered.send(request.source.path.clone()).unwrap();
        recv(&releases);
        Ok(report(request))
    });
    let old = harness.worker.request(request("held")).unwrap();
    recv(&entries);
    let cancelled = harness.worker.request(request("never-opened")).unwrap();
    assert!(harness.worker.cancel(&cancelled));
    release.send(()).unwrap();
    // A later generation provides the handshake proving the cancelled pending
    // source was bypassed, without racing a quick is_empty assertion.
    let next = harness.worker.request(request("after-cancel")).unwrap();
    assert_eq!(recv(&entries), std::path::Path::new("after-cancel"));
    assert!(matches!(settled(&harness.worker, &old), Status::Stale));
    assert!(matches!(
        settled(&harness.worker, &cancelled),
        Status::Stale
    ));
    release.send(()).unwrap();
    recv(&harness.notices);
    assert!(matches!(settled(&harness.worker, &next), Status::Ready(_)));
    harness.stop();
}

#[test]
fn drop_does_not_join_a_held_native_owner_and_cleanup_stays_on_worker() {
    let (entered, entries) = bounded(1);
    let (release, releases) = bounded(1);
    let (dropped, drops) = bounded(1);
    let harness = Harness::new(move |request, interrupted| {
        let _native = DropNotice(dropped.clone());
        entered.send(()).unwrap();
        recv(&releases);
        assert!(interrupted());
        Ok(report(request))
    });
    harness.worker.request(request("held-native")).unwrap();
    recv(&entries);
    // This would deadlock until the watchdog if Drop joined the native owner.
    let Harness {
        worker,
        notices: _,
        finished,
    } = harness;
    drop(worker);
    assert!(drops.is_empty());
    release.send(()).unwrap();
    assert_ne!(recv(&drops), std::thread::current().id());
    recv(&finished);
}
