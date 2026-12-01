use super::*;
use std::{
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};

fn pending_rotation(cache: &MediaCache, source: PathBuf, ticket: RefreshTicket) -> Held {
    let cache = cache.clone();
    Held::launch(move |entered, release| {
        let calls = AtomicUsize::new(0);
        let release = Mutex::new(release);
        *cache.before_revision_create.lock().unwrap() = Some(Arc::new(move || {
            if calls.fetch_add(1, Ordering::Relaxed) == 0 {
                entered.send(()).unwrap();
                release
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(8))
                    .expect("release the synthetic revision publication");
            }
        }));
        cache.waveform_with_ticket(&source, 1, 100, Some(&ticket), || waveform(7))
    })
}

#[test]
fn newer_local_refresh_does_not_wait_on_ui_and_publishes_after_admitted_rotation() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let old_ticket = cache.refresh_ticket(&fixture.source);
    let mut held = pending_rotation(&cache, fixture.source.clone(), old_ticket);
    if !held.entered() {
        drop(held);
        panic!("held actual revision publication was reached");
    }
    let mut newer = None;
    let observed = catch_unwind(AssertUnwindSafe(|| {
        let start = Instant::now();
        let ticket = cache.refresh_ticket(&fixture.source);
        let ui_elapsed = start.elapsed();
        let current = cache.clone();
        let source = fixture.source.clone();
        let (entered, began) = std::sync::mpsc::channel();
        let (completed, done) = std::sync::mpsc::channel();
        newer = Some(std::thread::spawn(move || {
            entered.send(()).unwrap();
            let result =
                current.waveform_with_ticket(&source, 1, 100, Some(&ticket), || waveform(9));
            let _ = completed.send(());
            result
        }));
        let began = began.recv_timeout(Duration::from_secs(2)).is_ok();
        let completed_early = done.recv_timeout(Duration::from_millis(300)).is_ok();
        (ui_elapsed, began, completed_early)
    }));
    // Release/join every worker even when the observed test body panics. No
    // assertion or propagation may delete this fixture while work is held.
    let old_result = held.release_and_join();
    let new_result = newer.map(|worker| worker.join());
    let (ui_elapsed, began, completed_early) = match observed {
        Ok(value) => value,
        Err(error) => resume_unwind(error),
    };
    let old_result = old_result.unwrap().unwrap();
    let new_result = new_result.unwrap().unwrap().unwrap();
    let reopened = fixture.cache();
    let saved = reopened
        .waveform(&fixture.source, 1, 100, || waveform(42))
        .unwrap();
    assert!(
        ui_elapsed < Duration::from_millis(500),
        "UI ticket creation waited on publication: {ui_elapsed:?}"
    );
    assert!(
        began && !completed_early,
        "new publication must follow the held old writer"
    );
    assert_eq!(
        (old_result.peaks[0], new_result.peaks[0], saved.peaks[0]),
        (7, 9, 9)
    );
}

#[test]
fn sibling_jobs_wait_for_the_shared_preparation_and_keep_both_assets_reachable() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let ticket = cache.refresh_ticket(&fixture.source);
    let mut held = pending_rotation(&cache, fixture.source.clone(), ticket.clone());
    if !held.entered() {
        drop(held);
        panic!("held actual revision publication was reached");
    }
    let mut sibling = None;
    let observed = catch_unwind(AssertUnwindSafe(|| {
        let current = cache.clone();
        let source = fixture.source.clone();
        let (computed, computation) = std::sync::mpsc::channel();
        sibling = Some(std::thread::spawn(move || {
            current.waveform_with_ticket(&source, 2, 100, Some(&ticket), || {
                let _ = computed.send(());
                waveform(9)
            })
        }));
        computation.recv_timeout(Duration::from_millis(300)).is_ok()
    }));
    let first_result = held.release_and_join();
    let second_result = sibling.map(|worker| worker.join());
    let computed_early = match observed {
        Ok(value) => value,
        Err(error) => resume_unwind(error),
    };
    let first_result = first_result.unwrap().unwrap();
    let second_result = second_result.unwrap().unwrap().unwrap();
    let reopened = fixture.cache();
    let first = reopened
        .waveform(&fixture.source, 1, 100, || waveform(42))
        .unwrap();
    let second = reopened
        .waveform(&fixture.source, 2, 100, || waveform(42))
        .unwrap();
    assert!(
        !computed_early,
        "no sibling compute may precede its prepared revision"
    );
    assert_eq!(
        (
            first_result.peaks[0],
            second_result.peaks[0],
            first.peaks[0],
            second.peaks[0]
        ),
        (7, 9, 7, 9)
    );
}
