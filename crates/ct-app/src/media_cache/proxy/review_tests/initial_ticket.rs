//! A superseded ticket must be rejected before destructive Initial admission.
use super::*;
use crate::media_cache::{observation::Event, transaction::Stage};
use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};

#[test]
fn superseded_ticket_at_initial_acquisition_preserves_owned_cache_bytes() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    cache
        .waveform(&fixture.source, 17, 100, || waveform(7))
        .unwrap();
    let before: Vec<_> = storage::owned_assets(&fixture.config)
        .unwrap()
        .into_iter()
        .map(|(_, path, _)| {
            let bytes = fs::read(&path).unwrap();
            (path, bytes)
        })
        .collect();
    assert!(
        before.len() >= 2,
        "real revision and waveform must be at risk"
    );
    let source_before = fs::read(&fixture.source).unwrap();
    let mut smaller = fixture.config.clone();
    smaller.max_bytes = 128;
    {
        // Isolate request admission from an unrelated configure-prune worker.
        // The ordinary persisted records exceed this accepted small budget.
        let mut current = cache.config.lock().unwrap();
        current.epoch += 1;
        current.value = Some(smaller);
    }
    let epoch = cache.proxy_epoch();
    let ticket = cache.refresh_ticket(&fixture.source);
    assert!(ticket.is_current());
    let calls = Arc::new(AtomicUsize::new(0));
    let replacement = Arc::new(Mutex::new(None));
    let observed = calls.clone();
    let newer = replacement.clone();
    let tickets = cache.tickets.clone();
    let source = fixture.source.clone();
    cache.set_observer(Arc::new(move |event| {
        if event == Event::Acquired(Stage::Initial) {
            observed.fetch_add(1, Ordering::Relaxed);
            // Tickets::create only changes the registry/atomic current flag;
            // it does not re-enter writes or the held disk budget lock.
            *newer.lock().unwrap() = Some(tickets.create(&source));
        }
    }));
    let progress = Cell::new(0);
    let result = cache.proxy_video(
        &fixture.source,
        &fixture.info,
        0,
        Some(&ticket),
        &|| false,
        |_| progress.set(progress.get() + 1),
    );
    let failure = result.err();
    cache.set_observer(Arc::new(|_| {}));

    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert!(!ticket.is_current());
    assert!(replacement.lock().unwrap().as_ref().unwrap().is_current());
    assert_eq!(cache.proxy_epoch(), epoch);
    assert_eq!(progress.get(), 0);
    for (path, bytes) in before {
        assert!(
            fs::read(&path).is_ok_and(|actual| actual == bytes),
            "superseded Initial admission must preserve owned cache bytes: {}",
            path.display()
        );
    }
    assert_eq!(fs::read(&fixture.source).unwrap(), source_before);
    assert_eq!(failure, Some(Failure::Stale));
}
