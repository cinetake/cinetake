use super::*;

#[test]
fn mixed_v1_v2_profile_one_bundles_share_exact_budget_and_reader_leases() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let opaque = fixture.install(&cache, false, b"CTPXIDX1");
    let alpha = fixture.install(&cache, true, b"CTPXIDX2");
    // These real shared OS leases deliberately do not require the current index
    // reader to understand V2: the legacy accounting control runs on old code.
    let readers: Vec<_> = [&opaque, &alpha]
        .into_iter()
        .map(|entry| {
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .open(entry.directory.join(LEASE))
                .unwrap();
            file.try_lock_shared().unwrap();
            file
        })
        .collect();
    {
        let _guard = budget::acquire(&fixture.config).unwrap();
        let bundles = inventory(&fixture.config).unwrap();
        assert_eq!(
            bundles.len(),
            2,
            "both index versions remain in the shared owner namespace"
        );
        let mut total = 8_u64;
        for entry in [&opaque, &alpha] {
            let bundle = bundles.iter().find(|b| b.path == entry.directory).unwrap();
            assert!(matches!(
                bundle.owner.key.asset,
                Asset::Proxy {
                    profile: 1,
                    stream: 0
                }
            ));
            assert_eq!(bundle.owner.key, entry.key);
            assert!(bundle.ready && bundle.active() && !bundle.retired);
            let actual: u64 = [OWNER, MANIFEST, VIDEO, INDEX, LEASE]
                .iter()
                .map(|name| fs::metadata(entry.directory.join(name)).unwrap().len())
                .sum();
            assert_eq!(bundle.accounted, actual);
            total += actual;
        }
        drop(bundles);
        total += storage::owned_assets(&fixture.config)
            .unwrap()
            .iter()
            .map(|(_, _, bytes)| *bytes)
            .sum::<u64>();
        let exact = CacheConfig {
            max_bytes: total,
            ..fixture.config.clone()
        };
        assert!(budget::admit(&exact, 0, None).unwrap());
        assert!(
            !budget::admit(&exact, 1, None).unwrap(),
            "neither leased index version may disappear from admission"
        );
        let smaller = CacheConfig {
            max_bytes: total - 1,
            ..fixture.config.clone()
        };
        assert!(!budget::admit(&smaller, 0, None).unwrap());
    }
    for entry in [&opaque, &alpha] {
        assert!(entry.directory.join(RETIRED).is_file());
        assert!(entry.video.is_file());
        assert_eq!(
            fs::read(entry.directory.join(INDEX)).unwrap(),
            entry.index_bytes
        );
    }
    assert!(cache.prune_proxies().unwrap());
    drop(readers);
    assert!(!cache.prune_proxies().unwrap());
    assert!(!opaque.directory.exists() && !alpha.directory.exists());
    assert!(opaque.source.is_file() && alpha.source.is_file());
    drop(cache);
    fixture.close();
}
