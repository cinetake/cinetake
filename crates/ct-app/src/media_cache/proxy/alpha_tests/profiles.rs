//! Small sources deliberately have identical dimensions in every representation.
//! Profile identity must therefore come from the owner/index/request contract.
use super::*;

type ProfileCase = (Profile, u32, &'static [u8; 8], &'static [u8; 8]);
const PROFILES: [ProfileCase; 3] = [
    (Profile::P360, 2, b"CTPXIDX3", b"CTPXIDX4"),
    (Profile::P720, 1, b"CTPXIDX1", b"CTPXIDX2"),
    (Profile::P1080, 3, b"CTPXIDX5", b"CTPXIDX6"),
];

fn request(cache: &MediaCache, entry: &Installed, profile: Profile) -> Ready {
    cache
        .proxy_video_with_profile(
            &entry.source,
            &entry.info,
            0,
            profile,
            None,
            &|| false,
            |_| panic!("a compatible profile must reuse its published bundle"),
        )
        .unwrap()
}

fn image(ready: &Ready, alpha: bool, time: Time) {
    let mut decoder =
        ct_media::proxy::ProxyDecoder::open(&ready.path, ready.index.clone()).unwrap();
    decoder.set_premultiplied(true);
    if alpha {
        assert_alpha(&mut decoder, time);
    } else {
        let frame = decoder.frame_at(time).unwrap().unwrap();
        assert_eq!(frame.pts, time);
        assert_eq!((frame.width, frame.height), (32, 24));
        assert_eq!(frame.pixel(5, 5), [120, 120, 200, 255]);
    }
}

#[test]
fn generated_profiles_publish_distinct_owners_and_reuse_without_encoding_again() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let mut retained = Vec::new();
    for alpha in [false, true] {
        let (source, info) = fixture.source(alpha);
        let before = fs::read(source).unwrap();
        for (profile, id, opaque_magic, alpha_magic) in PROFILES {
            let mut progress = 0;
            let ready = cache
                .proxy_video_with_profile(source, info, 0, profile, None, &|| false, |_| {
                    progress += 1;
                })
                .unwrap();
            assert_eq!(progress, 3);
            assert_eq!(ready.index.profile(), profile);
            let magic = if alpha { alpha_magic } else { opaque_magic };
            assert_eq!(&ready.index.encode().unwrap()[..8], magic);
            let owner: Owner = serde_json::from_slice(
                &fs::read(ready.path.parent().unwrap().join(OWNER)).unwrap(),
            )
            .unwrap();
            assert_eq!(
                owner.key.asset,
                Asset::Proxy {
                    stream: 0,
                    profile: id
                }
            );
            image(&ready, alpha, Time::from_millis(20));
            let second = fixture
                .cache()
                .proxy_video_with_profile(source, info, 0, profile, None, &|| false, |_| {
                    panic!("a generated representation must be reused across cache instances");
                })
                .unwrap();
            assert_eq!(second.path, ready.path);
            assert_eq!(second.index, ready.index);
            assert!(
                retained
                    .iter()
                    .all(|entry: &Ready| entry.path != ready.path)
            );
            drop(second);
            retained.push(ready);
        }
        assert_eq!(fs::read(source).unwrap(), before);
    }
    drop(retained);
    drop(cache);
    fixture.close();
}

#[test]
fn each_profile_reuses_its_literal_opaque_and_alpha_bundle_across_instances() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let independent = fixture.cache();
    let mut retained = Vec::new();
    for alpha in [false, true] {
        for (profile, id, opaque_magic, alpha_magic) in PROFILES {
            let magic = if alpha { alpha_magic } else { opaque_magic };
            let installed = fixture.install_profile(&cache, alpha, id, magic);
            let video = fs::read(&installed.video).unwrap();
            let source = fs::read(&installed.source).unwrap();
            let ready = request(&cache, &installed, profile);
            let second = request(&independent, &installed, profile);
            assert_eq!(ready.path, installed.video);
            assert_eq!(second.path, installed.video);
            assert_eq!(ready.index.profile(), profile);
            assert_eq!(ready.index.proxy_size(), (32, 24));
            assert_eq!(ready.index.encode().unwrap(), installed.index_bytes);
            assert_eq!(second.index.encode().unwrap(), installed.index_bytes);
            image(&ready, alpha, Time::from_millis(20));
            assert_eq!(fs::read(&installed.video).unwrap(), video);
            assert_eq!(fs::read(&installed.source).unwrap(), source);
            retained.push((ready, second));
        }
    }
    assert_eq!(retained.len(), 6);
    drop(retained);
    drop(independent);
    drop(cache);
    fixture.close();
}

#[test]
fn requested_owner_and_index_profiles_must_agree_despite_identical_dimensions() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let installed = fixture.install_profile(&cache, true, 2, b"CTPXIDX4");
    let guard = budget::acquire(&fixture.config).unwrap();
    let ready = load(&installed.directory, &installed.key, &installed.info).unwrap();
    assert_eq!(ready.index.proxy_size(), (32, 24));
    drop(ready);
    for other_id in [1, 3] {
        let mut requested = installed.key.clone();
        requested.asset = Asset::Proxy {
            stream: 0,
            profile: other_id,
        };
        assert!(
            load(&installed.directory, &requested, &installed.info).is_err(),
            "the requested profile must match the persisted owner"
        );
    }
    for magic in [b"CTPXIDX2", b"CTPXIDX6"] {
        let mut mismatched = installed.index_bytes.clone();
        mismatched[..8].copy_from_slice(magic);
        // The index itself is valid, including source and output dimensions.
        assert_eq!(
            ProxyIndex::decode(&mismatched).unwrap().proxy_size(),
            (32, 24)
        );
        fs::write(installed.directory.join(INDEX), mismatched).unwrap();
        assert!(
            load(&installed.directory, &installed.key, &installed.info).is_err(),
            "the selected owner cannot adopt another valid profile's index"
        );
    }
    fs::write(installed.directory.join(INDEX), &installed.index_bytes).unwrap();
    drop(load(&installed.directory, &installed.key, &installed.info).unwrap());
    drop(guard);
    drop(cache);
    fixture.close();
}

#[test]
fn mismatched_profile_is_rejected_before_opening_its_corrupt_native_video() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let installed = fixture.install_profile(&cache, false, 2, b"CTPXIDX1");
    let length = fs::metadata(&installed.video).unwrap().len() as usize;
    fs::write(&installed.video, vec![0x55; length]).unwrap();
    let mut progress = 0;
    let ready = cache
        .proxy_video_with_profile(
            &installed.source,
            &installed.info,
            0,
            Profile::P360,
            None,
            &|| false,
            |_| progress += 1,
        )
        .expect("metadata rejection must allow fresh generation from the original");
    assert_eq!(progress, 3);
    assert_ne!(ready.path, installed.video);
    assert_eq!(ready.index.profile(), Profile::P360);
    image(&ready, false, Time::from_millis(20));
    drop(ready);
    drop(cache);
    fixture.close();
}

#[test]
fn all_profile_leases_share_exact_admission_and_survive_removal_until_last_reader() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let independent = fixture.cache();
    let mut entries = Vec::new();
    let mut readers = Vec::new();
    let mut decoders = Vec::new();
    for (profile, id, _, magic) in PROFILES {
        let entry = fixture.install_profile(&cache, true, id, magic);
        let ready = request(&cache, &entry, profile);
        let mut decoder =
            ct_media::proxy::ProxyDecoder::open(&ready.path, ready.index.clone()).unwrap();
        decoder.set_premultiplied(true);
        assert_alpha(&mut decoder, Time::from_millis(20));
        entries.push(entry);
        readers.push(ready);
        decoders.push(decoder);
    }
    {
        let _guard = budget::acquire(&fixture.config).unwrap();
        let bundles = inventory(&fixture.config).unwrap();
        assert_eq!(bundles.len(), 3);
        let mut total = 8;
        for entry in &entries {
            let bundle = bundles.iter().find(|b| b.path == entry.directory).unwrap();
            let actual: u64 = [OWNER, MANIFEST, VIDEO, INDEX, LEASE]
                .iter()
                .map(|name| fs::metadata(entry.directory.join(name)).unwrap().len())
                .sum();
            assert_eq!(bundle.accounted, actual);
            assert!(bundle.active() && bundle.ready && !bundle.retired);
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
        assert!(!budget::admit(&exact, 1, None).unwrap());
    }
    independent
        .remove_proxy_videos(&entries[0].source, &entries[0].info, None, &|| false)
        .unwrap();
    assert!(independent.prune_proxies().unwrap());
    for (entry, decoder) in entries.iter().zip(&mut decoders) {
        assert!(entry.directory.join(RETIRED).is_file());
        assert_alpha(decoder, Time::from_millis(10));
        assert_eq!(
            fs::read(entry.directory.join(INDEX)).unwrap(),
            entry.index_bytes
        );
    }
    drop(decoders);
    assert!(independent.prune_proxies().unwrap());
    for ready in readers {
        let directory = ready.path.parent().unwrap().to_path_buf();
        drop(ready);
        independent.prune_proxies().unwrap();
        assert!(
            !directory.exists(),
            "each last reader releases its own profile"
        );
    }
    assert!(!independent.prune_proxies().unwrap());
    assert!(entries[0].source.is_file());
    drop(independent);
    drop(cache);
    fixture.close();
}

#[test]
fn unknown_profile_is_never_adopted_removed_or_counted_as_known_owned_bytes() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let foreign = fixture.install_profile(&cache, false, 99, b"CTPXIDX1");
    let names = [OWNER, MANIFEST, VIDEO, INDEX, LEASE];
    let before: Vec<_> = names
        .iter()
        .map(|name| fs::read(foreign.directory.join(name)).unwrap())
        .collect();
    let foreign_bytes: u64 = before.iter().map(|bytes| bytes.len() as u64).sum();
    assert!(foreign_bytes > 0);
    {
        let _guard = budget::acquire(&fixture.config).unwrap();
        assert!(inventory(&fixture.config).unwrap().is_empty());
        assert!(load(&foreign.directory, &foreign.key, &foreign.info).is_err());
    }
    let mut progress = 0;
    let ready = cache
        .proxy_video_with_profile(
            &foreign.source,
            &foreign.info,
            0,
            Profile::P720,
            None,
            &|| false,
            |_| progress += 1,
        )
        .unwrap();
    assert_eq!(
        progress, 3,
        "unknown profile cannot masquerade as a cache hit"
    );
    assert_ne!(ready.path, foreign.video);
    assert_eq!(ready.index.profile(), Profile::P720);
    image(&ready, false, Time::from_millis(20));
    {
        let _guard = budget::acquire(&fixture.config).unwrap();
        let bundles = inventory(&fixture.config).unwrap();
        assert_eq!(bundles.len(), 1);
        assert_eq!(bundles[0].path.join(VIDEO), ready.path);
        let total = 8
            + bundles.iter().map(|bundle| bundle.accounted).sum::<u64>()
            + storage::owned_assets(&fixture.config)
                .unwrap()
                .iter()
                .map(|(_, _, bytes)| *bytes)
                .sum::<u64>();
        drop(bundles);
        // This limit intentionally excludes foreign bytes; it is an admission
        // budget for recognized owned files, not a physical directory quota.
        let exact = CacheConfig {
            max_bytes: total,
            ..fixture.config.clone()
        };
        assert!(budget::admit(&exact, 0, None).unwrap());
        assert!(!budget::admit(&exact, 1, None).unwrap());
    }
    cache
        .remove_proxy_videos(&foreign.source, &foreign.info, None, &|| false)
        .unwrap();
    drop(ready);
    assert!(!cache.prune_proxies().unwrap());
    assert!(!foreign.directory.join(RETIRED).exists());
    for (name, bytes) in names.iter().zip(before) {
        assert_eq!(fs::read(foreign.directory.join(name)).unwrap(), bytes);
    }
    drop(cache);
    fixture.close();
}
