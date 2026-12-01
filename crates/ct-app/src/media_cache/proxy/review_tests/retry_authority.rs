//! Existing-API identity controls for the explicit preparation-retry path.
//! Generated source/cache files only. No fake Ready, token or decoder result.
use super::*;

fn marker(config: &CacheConfig, source: &Path) -> PathBuf {
    revision::path(config, &source.canonicalize().unwrap())
}

fn fail_before_publication(fixture: &Fixture, cache: &MediaCache) -> RefreshTicket {
    let ticket = cache.refresh_ticket(&fixture.source);
    let external = budget::acquire(&fixture.config).unwrap();
    assert!(cache.local_available());
    let computed = Cell::new(false);
    let value = cache
        .waveform_with_ticket(&fixture.source, 17, 100, Some(&ticket), || {
            computed.set(true);
            waveform(7)
        })
        .unwrap();
    assert!(
        computed.get(),
        "ordinary work computes fresh data after rejected preparation"
    );
    assert_eq!(value.peaks, vec![7; 100]);
    assert!(!marker(&fixture.config, &fixture.source).exists());
    drop(external);
    ticket
}

fn reject_without_native(
    cache: &MediaCache,
    source: &Path,
    info: &MediaInfo,
    ticket: &RefreshTicket,
) {
    let calls = Cell::new(0);
    let result = cache.proxy_video(source, info, 0, Some(ticket), &|| false, |_| {
        calls.set(calls.get() + 1);
    });
    let failure = result.as_ref().err().cloned();
    drop(result);
    assert!(
        failure.is_some(),
        "invalid source authority must not return a Ready proxy"
    );
    assert_eq!(
        calls.get(),
        0,
        "invalid authority must not begin native generation"
    );
}

#[test]
fn accepted_proxy_ticket_does_not_recreate_an_evicted_revision() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let ticket = cache.refresh_ticket(&fixture.source);
    let ready = fixture.generate(&cache, Some(&ticket));
    assert_picture(&ready, &fixture.source);
    let video_before = fs::read(&ready.path).unwrap();
    let source_before = fs::read(&fixture.source).unwrap();
    let path = marker(&fixture.config, &fixture.source);
    assert!(path.is_file());
    fs::remove_file(&path).unwrap(); // Only this fixture's owned cache metadata.
    reject_without_native(&cache, &fixture.source, &fixture.info, &ticket);
    assert!(
        !path.exists(),
        "explicit Generate must not revive accepted-but-evicted authority"
    );
    assert_eq!(fs::read(&ready.path).unwrap(), video_before);
    assert_eq!(fs::read(&fixture.source).unwrap(), source_before);
    assert_picture(&ready, &fixture.source);
    drop(ready);
}

#[test]
fn accepted_proxy_ticket_does_not_adopt_a_competing_owners_revision() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let ticket = cache.refresh_ticket(&fixture.source);
    let ready = fixture.generate(&cache, Some(&ticket));
    assert_picture(&ready, &fixture.source);
    let path = marker(&fixture.config, &fixture.source);
    let initial = fs::read(&path).unwrap();
    let independent = fixture.cache();
    let newer = independent.refresh_ticket(&fixture.source);
    independent
        .waveform_with_ticket(&fixture.source, 17, 100, Some(&newer), || waveform(9))
        .unwrap();
    let current = fs::read(&path).unwrap();
    assert_ne!(
        current, initial,
        "actual independent refresh publishes a different token"
    );
    assert!(
        ticket.is_current(),
        "independent owners do not share in-memory ticket retirement"
    );
    reject_without_native(&cache, &fixture.source, &fixture.info, &ticket);
    assert_eq!(fs::read(&path).unwrap(), current);
    assert_eq!(
        independent
            .waveform_with_ticket(&fixture.source, 17, 100, Some(&newer), || {
                panic!("the competing owner's accepted asset remains reachable")
            })
            .unwrap()
            .peaks,
        vec![9; 100]
    );
    assert_picture(&ready, &fixture.source);
    drop(ready);
}

#[test]
fn failed_preparation_cannot_retry_in_another_cache_epoch() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let ticket = fail_before_publication(&fixture, &cache);
    let mut changed = fixture.config.clone();
    changed.directory = fixture.config.directory.with_file_name("other-cache");
    let independent = configured(&changed);
    independent
        .waveform(&fixture.source, 17, 100, || waveform(9))
        .unwrap();
    let path = marker(&changed, &fixture.source);
    let before = fs::read(&path).unwrap();
    {
        // As in existing side-effect controls, isolate epoch identity without
        // starting a second unrelated configure-prune worker.
        let mut current = cache.config.lock().unwrap();
        current.epoch += 1;
        current.value = Some(changed);
    }
    reject_without_native(&cache, &fixture.source, &fixture.info, &ticket);
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(!marker(&fixture.config, &fixture.source).exists());
    assert_eq!(
        independent
            .waveform(&fixture.source, 17, 100, || {
                panic!("new-cache accepted data must survive old-ticket retry")
            })
            .unwrap()
            .peaks,
        vec![9; 100]
    );
}

#[test]
fn failed_preparation_cannot_move_to_an_independent_owner_with_the_same_epoch() {
    let fixture = Fixture::new();
    let original = fixture.cache();
    let ticket = fail_before_publication(&fixture, &original);
    let mut other_config = fixture.config.clone();
    other_config.directory = fixture.config.directory.with_file_name("other-owner-cache");
    let independent = configured(&other_config);
    assert_eq!(
        original.proxy_epoch(),
        independent.proxy_epoch(),
        "numeric epochs can coincide across owners"
    );
    independent
        .waveform(&fixture.source, 17, 100, || waveform(9))
        .unwrap();
    let path = marker(&other_config, &fixture.source);
    let before = fs::read(&path).unwrap();
    reject_without_native(&independent, &fixture.source, &fixture.info, &ticket);
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(!marker(&fixture.config, &fixture.source).exists());
    assert_eq!(
        independent
            .waveform(&fixture.source, 17, 100, || {
                panic!("independent owner keeps its original accepted data")
            })
            .unwrap()
            .peaks,
        vec![9; 100]
    );
}

#[test]
fn failed_preparation_cannot_retry_after_a_new_reload_supersedes_it() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let old = fail_before_publication(&fixture, &cache);
    let current = cache.refresh_ticket(&fixture.source);
    cache
        .waveform_with_ticket(&fixture.source, 17, 100, Some(&current), || waveform(9))
        .unwrap();
    let path = marker(&fixture.config, &fixture.source);
    let before = fs::read(&path).unwrap();
    assert!(!old.is_current());
    reject_without_native(&cache, &fixture.source, &fixture.info, &old);
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(
        cache
            .waveform_with_ticket(&fixture.source, 17, 100, Some(&current), || {
                panic!("superseding Reload keeps its accepted data")
            })
            .unwrap()
            .peaks,
        vec![9; 100]
    );
}

#[test]
fn failed_preparation_cannot_retry_for_another_exact_source_path() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let old = fail_before_publication(&fixture, &cache);
    let other = fixture.source.with_file_name("other-generated.mkv");
    fs::copy(&fixture.source, &other).unwrap();
    let source_before = fs::read(&other).unwrap();
    cache.waveform(&other, 17, 100, || waveform(9)).unwrap();
    let path = marker(&fixture.config, &other);
    let before = fs::read(&path).unwrap();
    reject_without_native(&cache, &other, &fixture.info, &old);
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(fs::read(&other).unwrap(), source_before);
    assert!(!marker(&fixture.config, &fixture.source).exists());
    assert_eq!(
        cache
            .waveform(&other, 17, 100, || {
                panic!("other-source accepted data must remain unchanged")
            })
            .unwrap()
            .peaks,
        vec![9; 100]
    );
}
