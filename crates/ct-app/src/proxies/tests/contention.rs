//! Real configure-prune and generated proxy work at controlled ownership boundaries.
use super::*;
use crate::media_cache::{observation::Event, transaction::Stage};
use std::sync::atomic::{AtomicUsize, Ordering};

const WAIT: Duration = Duration::from_secs(10);
mod hold;
mod metadata;
mod pictures;
mod refresh_retry;
use hold::{Hold, Managed, NativeGate, NativeJob};

#[test]
fn own_configure_prune_does_not_fail_the_actual_manager_generation() {
    let mut fixture = Fixture::new();
    let before = fixture.project.clone();
    let mut manager = Managed::default();
    let mut hold = Hold::configure(&mut fixture, false);
    manager
        .0
        .start(
            fixture.library.proxy_cache(),
            fixture.request(1),
            Arc::new(|| {}),
        )
        .unwrap();
    let contention = hold.contended(Stage::Initial);
    hold.release();
    fixture.finish(&mut manager.0, 1);
    let status = manager.0.status(MediaId(1));
    let proxy = manager.0.proxy(MediaId(1), 0);
    let ready = proxy.is_some();
    if let Some(proxy) = proxy {
        pictures::manager_proxy(&fixture, proxy);
    }
    assert_eq!(fixture.project, before);
    fixture.close(std::mem::take(&mut manager.0));
    assert!(
        matches!(status, Status::Ready { streams: 1, .. }),
        "own maintenance must not fail Generate: {status:?}; observed {contention:?}"
    );
    assert!(ready);
}

#[test]
fn cancel_while_waiting_keeps_one_manager_owner_until_maintenance_finishes() {
    let mut fixture = Fixture::new();
    let mut manager = Managed::default();
    let mut hold = Hold::configure(&mut fixture, false);
    let cache = fixture.library.proxy_cache();
    manager
        .0
        .start(cache.clone(), fixture.request(1), Arc::new(|| {}))
        .unwrap();
    let contention = hold.contended(Stage::Initial);
    manager.0.cancel();
    manager.0.poll(1, &fixture.library, &fixture.project);
    assert_eq!(manager.0.status(MediaId(1)), Status::Cancelling);
    assert_eq!(
        manager.0.start(cache, fixture.request(1), Arc::new(|| {})),
        Err(Failure::Busy)
    );
    hold.release();
    fixture.finish(&mut manager.0, 1);
    let status = manager.0.status(MediaId(1));
    assert_eq!(manager.0.ready_streams(MediaId(1)), 0);
    fixture.close(std::mem::take(&mut manager.0));
    assert_eq!(status, Status::Cancelled);
    assert_eq!(
        contention,
        Event::LocalWait(Stage::Initial),
        "cancellation covered an actual local wait"
    );
}

#[test]
fn same_epoch_prune_during_native_encoding_does_not_discard_the_finished_proxy() {
    let mut fixture = Fixture::new();
    let mut job = NativeJob::default();
    let (native, progress) = NativeGate::new();
    let mut hold = Hold::configure(&mut fixture, true);
    let cache = fixture.library.proxy_cache();
    let request = fixture.request(1);
    let count = Arc::new(AtomicUsize::new(0));
    let observed = count.clone();
    let check = cache.clone();
    job.0 = Some(std::thread::spawn(move || {
        cache.proxy_video(
            &request.path,
            &request.info,
            0,
            request.refresh.as_ref(),
            &|| false,
            |value| {
                if observed.fetch_add(1, Ordering::SeqCst) == 0 {
                    assert!(
                        check.local_available(),
                        "native progress must not own the metadata mutex"
                    );
                }
                progress(value);
            },
        )
    }));
    native.wait();
    hold.start_prune();
    native.release();
    let contention = hold.contended(Stage::Publish);
    hold.release();
    let result = job.finish();
    let failure = result.as_ref().err().cloned();
    let count = count.load(Ordering::SeqCst);
    if let Ok(ready) = &result {
        pictures::published(&fixture, ready);
    }
    drop(result);
    fixture.close(Manager::default());
    assert!(
        failure.is_none(),
        "own maintenance must not discard native output: {failure:?}; observed {contention:?}"
    );
    assert_eq!(count, 6, "one native generation, never a whole-job retry");
}
mod command_retry;
