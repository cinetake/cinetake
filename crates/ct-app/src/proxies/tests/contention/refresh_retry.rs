//! Actual Reload preparation failure followed by one explicit Generate.
//! The independent file lock is released before the behavior assertion.

use super::*;
use std::io::Read;

#[test]
fn explicit_generate_recovers_reload_preparation_after_external_budget_lock_releases() {
    let mut fixture = Fixture::new();
    let mut alias = fixture.project.media[0].clone();
    alias.id = MediaId(2);
    fixture.project.media.push(alias);
    fixture.library.reset_for(&fixture.project);
    fixture.settle_library();
    let before_project = fixture.project.clone();
    let source = fixture.project.media[0].path.clone();
    let source_bytes = std::fs::read(&source).unwrap();
    let previous: Vec<_> = [MediaId(1), MediaId(2)]
        .into_iter()
        .map(|id| {
            let entry = fixture.library.get(id).unwrap();
            (entry.generation(), entry.thumbnail.as_ref().unwrap().id())
        })
        .collect();

    // Finish the actual configure-prune for a fresh owned cache. This ensures
    // there is no scheduled local maintenance racing our independent file lock.
    let mut configured = Hold::configure(&mut fixture, false);
    configured.release();
    drop(configured);
    let directory = fixture.directory.path().join("controlled-cache");
    let cache = fixture.library.proxy_cache();
    let epoch = cache.proxy_epoch();
    let mut manager = Managed::default();

    // Open the existing valid lock created by real cache maintenance. This is a
    // separate OS lock owner, not the MediaCache writes mutex or a fake result.
    let lock_path = directory.join(".ct-budget-v1");
    let mut external = std::fs::File::options()
        .read(true)
        .write(true)
        .open(&lock_path)
        .unwrap();
    let mut magic = [0_u8; 8];
    external.read_exact(&mut magic).unwrap();
    assert_eq!(&magic, b"CTBUDG01");
    external.try_lock().unwrap();
    assert!(
        cache.local_available(),
        "independent owner must not hold our local mutex"
    );
    let competing = std::fs::File::options()
        .read(true)
        .write(true)
        .open(&lock_path)
        .unwrap();
    assert!(
        matches!(competing.try_lock(), Err(std::fs::TryLockError::WouldBlock)),
        "the real cross-owner disk lock is held"
    );
    drop(competing);

    fixture.library.reload_path(&fixture.project, &source);
    fixture.settle_library();
    let requests: Vec<_> = [MediaId(1), MediaId(2)]
        .into_iter()
        .enumerate()
        .map(|(i, id)| {
            let entry = fixture.library.get(id).unwrap();
            assert_ne!(entry.generation(), previous[i].0);
            assert!(!entry.thumbnail_pending);
            assert_ne!(
                entry.thumbnail.as_ref().unwrap().id(),
                previous[i].1,
                "actual Reload returned a newly uploaded thumbnail for each alias"
            );
            let request = fixture.library.proxy_request(1, id).unwrap();
            assert!(
                request.refresh.is_some(),
                "Generate must carry the failed Reload ticket"
            );
            request
        })
        .collect();
    let assets = crate::media_cache::namespace_directory(&directory);
    assert!(
        !assets.exists() || std::fs::read_dir(&assets).unwrap().next().is_none(),
        "blocked fresh-cache preparation must not publish a source revision or asset"
    );

    // Failure during Reload must not permanently disable the later user action.
    // There is no intervening Reload/configure, retry loop or fabricated ticket.
    drop(external);
    manager
        .0
        .start(cache.clone(), requests[0].clone(), Arc::new(|| {}))
        .unwrap();
    fixture.finish(&mut manager.0, 1);
    let outcome = manager.0.status(MediaId(1));
    let first = manager.0.proxy(MediaId(1), 0);
    let second = manager.0.proxy(MediaId(2), 0);
    if let Some(proxy) = first.as_ref() {
        pictures::manager_proxy(&fixture, proxy.clone());
    }
    assert_eq!(
        cache.proxy_epoch(),
        epoch,
        "Generate did not change cache configuration"
    );
    assert_eq!(fixture.project, before_project);
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    for request in &requests {
        assert_eq!(
            fixture.library.get(request.media).unwrap().generation(),
            request.generation,
            "Generate did not secretly Reload an alias"
        );
    }
    let shared_ready = first.is_some() && first == second;
    drop(first);
    drop(second);
    drop(requests);
    drop(cache);
    fixture.close(std::mem::take(&mut manager.0));

    assert!(
        matches!(
            outcome,
            Status::Ready {
                streams: 1,
                unsupported: 0
            }
        ),
        "one explicit Generate must recover after external contention ends, using the existing Reload ticket: {outcome:?}"
    );
    assert!(
        shared_ready,
        "exact-path aliases must adopt one shared ready descriptor"
    );
}
