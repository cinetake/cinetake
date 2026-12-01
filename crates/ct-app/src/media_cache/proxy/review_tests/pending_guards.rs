//! Changes at the actual pre-publication callback of a pending proxy ticket.
//! Synchronous checkpoints; no timer, worker watchdog, native fake or user media.
use super::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[derive(Clone, Copy)]
enum Change {
    Cancel,
    Supersede,
    Epoch,
}

#[test]
fn pending_proxy_cancelled_at_revision_creation_does_not_publish() {
    rejected_at_revision_creation(Change::Cancel, false);
}

#[test]
fn pending_proxy_superseded_at_revision_creation_does_not_publish() {
    rejected_at_revision_creation(Change::Supersede, false);
}

#[test]
fn pending_proxy_changed_epoch_at_revision_creation_does_not_publish() {
    rejected_at_revision_creation(Change::Epoch, false);
}

#[test]
fn failed_proxy_retry_cancelled_at_revision_creation_does_not_publish() {
    rejected_at_revision_creation(Change::Cancel, true);
}

#[test]
fn failed_proxy_retry_superseded_at_revision_creation_does_not_publish() {
    rejected_at_revision_creation(Change::Supersede, true);
}

#[test]
fn failed_proxy_retry_changed_epoch_at_revision_creation_does_not_publish() {
    rejected_at_revision_creation(Change::Epoch, true);
}

fn rejected_at_revision_creation(change: Change, retry: bool) {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let ticket = cache.refresh_ticket(&fixture.source);
    if retry {
        let external = budget::acquire(&fixture.config).unwrap();
        cache
            .waveform_with_ticket(&fixture.source, 17, 100, Some(&ticket), || waveform(7))
            .unwrap();
        drop(external);
    }
    let original = fs::read(&fixture.source).unwrap();
    let canonical = fixture.source.canonicalize().unwrap();
    let marker = revision::path(&fixture.config, &canonical);
    assert!(!marker.exists());
    assert!(storage::owned_assets(&fixture.config).unwrap().is_empty());

    let cancelled = Arc::new(AtomicBool::new(false));
    let observed = Arc::new(AtomicUsize::new(0));
    let replacement = Arc::new(std::sync::Mutex::new(None));
    let initial_epoch = cache.proxy_epoch().unwrap();
    {
        // Capture components rather than MediaCache itself: the installed hook
        // must not form a cycle with its owning before_revision_create Arc.
        let stop = cancelled.clone();
        let calls = observed.clone();
        let tickets = cache.tickets.clone();
        let source = fixture.source.clone();
        let config = cache.config.clone();
        let newer = replacement.clone();
        *cache.before_revision_create.lock().unwrap() = Some(Arc::new(move || {
            calls.fetch_add(1, Ordering::Relaxed);
            match change {
                Change::Cancel => stop.store(true, Ordering::Release),
                Change::Supersede => {
                    *newer.lock().unwrap() = Some(tickets.create(&source));
                }
                Change::Epoch => {
                    // As in existing side-effect fixtures, change the real
                    // configuration identity without an unrelated prune worker.
                    let mut current = config.lock().unwrap();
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
        &|| cancelled.load(Ordering::Acquire),
        |_| progress.set(progress.get() + 1),
    );
    // Remove the callback before any assertion, and release any unexpected
    // successful reader before the generated fixture can be destroyed.
    *cache.before_revision_create.lock().unwrap() = None;
    let failure = result.err();

    assert_eq!(observed.load(Ordering::Relaxed), 1);
    match change {
        Change::Cancel => assert!(cancelled.load(Ordering::Acquire)),
        Change::Supersede => {
            assert!(!ticket.is_current());
            assert!(replacement.lock().unwrap().as_ref().unwrap().is_current());
        }
        Change::Epoch => assert_eq!(cache.proxy_epoch(), Some(initial_epoch + 1)),
    }
    assert_eq!(progress.get(), 0, "rejected preparation must not generate");
    assert_eq!(fs::read(&fixture.source).unwrap(), original);
    assert!(
        !marker.exists(),
        "a request invalidated at revision creation must not publish a token"
    );
    assert!(
        storage::owned_assets(&fixture.config).unwrap().is_empty(),
        "rejected preparation must not leave owned revision or asset bytes"
    );
    assert_eq!(
        failure,
        Some(match change {
            Change::Cancel => Failure::Cancelled,
            Change::Supersede | Change::Epoch => Failure::Stale,
        }),
        "the preparation boundary preserves the typed rejection"
    );
}
