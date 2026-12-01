//! Late cancellation/staleness in preparation diagnostics, not a deletion fix.
use super::*;
use crate::media_cache::{observation::Event, transaction::Stage};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[test]
fn cancelled_after_preparation_diagnostic_acquisition_keeps_typed_error_and_bytes() {
    changed_during_diagnostic(true);
}

#[test]
fn changed_epoch_after_preparation_diagnostic_acquisition_keeps_typed_error_and_bytes() {
    changed_during_diagnostic(false);
}

fn changed_during_diagnostic(cancel: bool) {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    cache
        .waveform(&fixture.source, 17, 100, || waveform(7))
        .unwrap();
    let marker = revision::path(&fixture.config, &fixture.source.canonicalize().unwrap());
    assert!(marker.is_file(), "the real seed published a revision");
    // Replace only this test's own generated marker. An unrecognized envelope
    // must never be treated as proof of ownership or repaired by this request.
    let foreign = b"unrecognized fixture revision: preserve exactly\0\xff";
    fs::write(&marker, foreign).unwrap();
    assert!(revision::current(&fixture.config, &fixture.source.canonicalize().unwrap()).is_err());
    let before: Vec<_> = storage::owned_assets(&fixture.config)
        .unwrap()
        .into_iter()
        .map(|(_, path, _)| {
            let bytes = fs::read(&path).unwrap();
            (path, bytes)
        })
        .collect();
    assert!(
        !before.is_empty(),
        "the real waveform remains an owned asset"
    );
    let source_before = fs::read(&fixture.source).unwrap();
    let epoch = cache.proxy_epoch().unwrap();
    let ticket = cache.refresh_ticket(&fixture.source);
    let stop = Arc::new(AtomicBool::new(false));
    let observed = Arc::new(AtomicUsize::new(0));
    {
        let stop = stop.clone();
        let seen = observed.clone();
        let configuration = cache.config.clone();
        // The observer captures only components; it cannot keep its own cache
        // observer Arc alive through a reference cycle.
        cache.set_observer(Arc::new(move |event| {
            if event == Event::Acquired(Stage::Preparation) {
                seen.fetch_add(1, Ordering::Relaxed);
                if cancel {
                    stop.store(true, Ordering::Release);
                } else {
                    // No unrelated configure-prune worker participates.
                    let mut current = configuration.lock().unwrap();
                    current.epoch = current.epoch.checked_add(1).unwrap();
                }
            }
        }));
    }
    let progress = Cell::new(0);
    let result = cache.proxy_video(
        &fixture.source,
        &fixture.info,
        0,
        Some(&ticket),
        &|| stop.load(Ordering::Acquire),
        |_| progress.set(progress.get() + 1),
    );
    let failure = result.err();
    cache.set_observer(Arc::new(|_| {}));

    assert_eq!(observed.load(Ordering::Relaxed), 1);
    assert_eq!(stop.load(Ordering::Acquire), cancel);
    assert_eq!(cache.proxy_epoch(), Some(epoch + u64::from(!cancel)));
    assert!(
        ticket.is_current(),
        "no superseding ticket caused this rejection"
    );
    assert_eq!(progress.get(), 0, "failed preparation must not generate");
    assert_eq!(fs::read(&marker).unwrap(), foreign);
    assert_eq!(fs::read(&fixture.source).unwrap(), source_before);
    for (path, bytes) in before {
        assert!(
            fs::read(&path).is_ok_and(|actual| actual == bytes),
            "preparation diagnostics preserve owned cache bytes: {}",
            path.display()
        );
    }
    assert_eq!(
        failure,
        Some(if cancel {
            Failure::Cancelled
        } else {
            Failure::Stale
        }),
        "a request changed after diagnostic acquisition keeps its precise typed error"
    );
}
