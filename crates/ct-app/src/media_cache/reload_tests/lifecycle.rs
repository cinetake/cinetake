use super::*;

#[test]
fn missing_revision_never_revives_an_old_disk_key() {
    let fixture = Fixture::new();
    let old = fixture.cache();
    old.waveform(&fixture.source, 1, 100, || waveform(7))
        .unwrap();
    let marker = fixture.revision_path();
    if marker.exists() {
        std::fs::remove_file(marker).unwrap();
    }
    let new = fixture.cache();
    let result = new
        .waveform(&fixture.source, 1, 100, || waveform(9))
        .unwrap();
    assert_eq!(
        result.peaks[0], 9,
        "absent metadata must allocate a fresh identity"
    );
}

#[test]
fn foreign_revision_is_preserved_and_disables_disk_reads_and_writes() {
    let fixture = Fixture::new();
    let marker = fixture.revision_path();
    std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
    std::fs::write(&marker, b"not an owned revision").unwrap();
    let cache = fixture.cache();
    let first = cache
        .waveform(&fixture.source, 1, 100, || waveform(7))
        .unwrap();
    let second = cache
        .waveform(&fixture.source, 1, 100, || waveform(9))
        .unwrap();
    let ticket = cache.refresh_ticket(&fixture.source);
    let fresh = cache
        .waveform_with_ticket(&fixture.source, 1, 100, Some(&ticket), || waveform(11))
        .unwrap();
    assert_eq!(std::fs::read(marker).unwrap(), b"not an owned revision");
    assert_eq!(
        (first.peaks[0], second.peaks[0], fresh.peaks[0]),
        (7, 9, 11)
    );
}

#[test]
fn a_superseded_ticket_cannot_rotate_back_over_a_newer_refresh() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let older = cache.refresh_ticket(&fixture.source);
    let newer = cache.refresh_ticket(&fixture.source);
    let fresh = cache
        .waveform_with_ticket(&fixture.source, 1, 100, Some(&newer), || waveform(9))
        .unwrap();
    let obsolete = cache
        .waveform_with_ticket(&fixture.source, 1, 100, Some(&older), || waveform(7))
        .unwrap();
    let reopened = fixture.cache();
    let saved = reopened
        .waveform(&fixture.source, 1, 100, || panic!("new revision persisted"))
        .unwrap();
    assert_eq!(fresh.peaks[0], 9);
    assert_eq!(
        obsolete.peaks[0], 7,
        "obsolete work can compute but must bypass disk"
    );
    assert_eq!(saved.peaks[0], 9);
}

#[test]
fn prepared_ticket_does_not_recreate_or_switch_revision_after_marker_eviction() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let ticket = cache.refresh_ticket(&fixture.source);
    cache
        .waveform_with_ticket(&fixture.source, 1, 100, Some(&ticket), || waveform(7))
        .unwrap();
    let marker = fixture.revision_path();
    if marker.exists() {
        std::fs::remove_file(&marker).unwrap();
    }
    // Revisit the same asset: returning a captured token after marker eviction
    // would expose its old, still-present cached payload instead of this compute.
    let late = cache
        .waveform_with_ticket(&fixture.source, 1, 100, Some(&ticket), || waveform(8))
        .unwrap();
    let recreated = marker.exists();
    let reopened = fixture.cache();
    let saved = reopened
        .waveform(&fixture.source, 1, 100, || waveform(9))
        .unwrap();
    assert_eq!(late.peaks[0], 8);
    assert!(
        !recreated,
        "a prepared ticket cannot republish an evicted revision"
    );
    assert_eq!(saved.peaks[0], 9);
}

#[test]
fn explicit_refresh_does_not_adopt_a_competing_ordinary_creators_revision() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let fixture = Fixture::new();
    let ordinary = fixture.cache();
    let current = fixture.cache();
    let entered = Arc::new(AtomicUsize::new(0));
    let observed = entered.clone();
    let source = fixture.source.clone();
    *current.before_revision_create.lock().unwrap() = Some(Arc::new(move || {
        observed.fetch_add(1, Ordering::Relaxed);
        // Actual independent cache operation wins the creation race and already
        // publishes a payload before the refreshing owner attempts no-clobber.
        ordinary.waveform(&source, 1, 100, || waveform(7)).unwrap();
    }));
    let ticket = current.refresh_ticket(&fixture.source);
    let fresh = current
        .waveform_with_ticket(&fixture.source, 1, 100, Some(&ticket), || waveform(9))
        .unwrap();
    let reopened = fixture.cache();
    let saved = reopened
        .waveform(&fixture.source, 1, 100, || {
            panic!("refresh persisted its own identity")
        })
        .unwrap();
    assert_eq!(
        entered.load(Ordering::Relaxed),
        1,
        "exercise actual no-clobber race boundary"
    );
    assert_eq!((fresh.peaks[0], saved.peaks[0]), (9, 9));
}
