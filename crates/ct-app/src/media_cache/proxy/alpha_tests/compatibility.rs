use super::*;

#[test]
fn opaque_v1_persisted_bundle_reuses_native_pixels_and_exact_index_bytes() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let installed = fixture.install(&cache, false, b"CTPXIDX1");
    let before = fs::read(&installed.video).unwrap();
    let ready = hit(&cache, &installed);
    let second = hit(&fixture.cache(), &installed);
    assert_eq!(ready.path, installed.video);
    assert_eq!(second.path, installed.video);
    assert_eq!(ready.index.encode().unwrap(), installed.index_bytes);
    assert_eq!(second.index.encode().unwrap(), installed.index_bytes);
    let mut decoder =
        ct_media::proxy::ProxyDecoder::open(&ready.path, ready.index.clone()).unwrap();
    decoder.set_premultiplied(true);
    let picture = decoder.frame_at(Time::from_millis(20)).unwrap().unwrap();
    assert_eq!(picture.pts, Time::from_millis(20));
    assert_eq!(picture.pixel(5, 5), [120, 120, 200, 255]);
    assert_eq!(fs::read(&installed.video).unwrap(), before);
    drop(decoder);
    drop(second);
    drop(ready);
    drop(cache);
    fixture.close();
}

#[test]
fn alpha_v2_cache_hit_decodes_real_pixels_without_regeneration() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let installed = fixture.install(&cache, true, b"CTPXIDX2");
    let original = fs::read(&installed.source).unwrap();
    let ready = hit(&cache, &installed);
    let second = hit(&fixture.cache(), &installed);
    assert_eq!(ready.path, installed.video);
    assert_eq!(second.path, installed.video);
    assert_eq!(ready.index.encode().unwrap(), installed.index_bytes);
    let mut decoder =
        ct_media::proxy::ProxyDecoder::open(&ready.path, ready.index.clone()).unwrap();
    decoder.set_premultiplied(true);
    assert_alpha(&mut decoder, Time::from_millis(20));
    assert_alpha(&mut decoder, Time::ZERO);
    assert_eq!(fs::read(&installed.source).unwrap(), original);
    drop(decoder);
    drop(second);
    drop(ready);
    drop(cache);
    fixture.close();
}

#[test]
fn alpha_reader_remains_usable_through_independent_retirement_until_last_lease() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let installed = fixture.install(&cache, true, b"CTPXIDX2");
    let before = fs::read(&installed.video).unwrap();
    let ready = hit(&cache, &installed);
    let mut decoder =
        ct_media::proxy::ProxyDecoder::open(&ready.path, ready.index.clone()).unwrap();
    decoder.set_premultiplied(true);
    assert_alpha(&mut decoder, Time::from_millis(20));
    let independent = fixture.cache();
    independent
        .remove_proxy_videos(&installed.source, &installed.info, None, &|| false)
        .unwrap();
    assert!(installed.directory.join(RETIRED).is_file());
    assert!(independent.prune_proxies().unwrap());
    assert_eq!(fs::read(&installed.video).unwrap(), before);
    assert_alpha(&mut decoder, Time::from_millis(10));
    drop(decoder);
    assert!(
        independent.prune_proxies().unwrap(),
        "the Ready descriptor still owns a reader lease"
    );
    drop(ready);
    assert!(!independent.prune_proxies().unwrap());
    assert!(!installed.directory.exists());
    assert!(installed.source.is_file());
    drop(independent);
    drop(cache);
    fixture.close();
}

#[test]
fn frozen_v1_reader_rejects_v2_before_native_open_but_v1_still_reads() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let opaque = fixture.install(&cache, false, b"CTPXIDX1");
    let alpha = fixture.install(&cache, true, b"CTPXIDX2");
    let legacy = legacy_index::ProxyIndex::decode(&opaque.index_bytes).unwrap();
    assert_eq!(legacy.original_stream_index(), 0);
    assert_eq!(legacy.source_size(), (32, 24));
    assert_eq!(legacy.proxy_size(), (32, 24));
    assert_eq!(legacy.frame_count(), 3);
    assert_eq!(legacy.tolerance(), Time::ZERO);
    assert_eq!(
        legacy.video_bytes(),
        fs::metadata(&opaque.video).unwrap().len()
    );
    assert_eq!(
        legacy.timestamps(),
        &[Time::ZERO, Time::from_millis(10), Time::from_millis(20)]
    );
    assert_eq!(legacy.ordinal(Time::from_millis(15)), 1);
    assert_eq!(legacy.encode().unwrap(), opaque.index_bytes);

    // This is the frozen V1 index gate plus the old load-before-native-open
    // ordering, not an invocation of a separately installed legacy executable.
    let open = |bytes: &[u8], video: &Path| -> ct_media::proxy::Result<ct_media::VideoDecoder> {
        let index = legacy_index::ProxyIndex::decode(bytes)?;
        Ok(ct_media::VideoDecoder::open(
            video,
            Some(index.original_stream_index()),
        )?)
    };
    let mut decoder = open(&opaque.index_bytes, &opaque.video).unwrap();
    assert_eq!(
        decoder
            .frame_at(Time::from_millis(20))
            .unwrap()
            .unwrap()
            .pixel(5, 5),
        [120, 120, 200, 255]
    );
    drop(decoder);
    let absent = alpha.directory.join("does-not-exist.mkv");
    assert!(matches!(
        open(&alpha.index_bytes, &absent),
        Err(ct_media::proxy::ProxyError::Index("size or version"))
    ));
    assert!(!absent.exists());
    // The frozen reader's rejection is not authority to reclaim active bundles;
    // shared inventory/lease accounting is exercised separately.
    drop(cache);
    fixture.close();
}
