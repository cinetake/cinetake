use super::*;

#[test]
fn corrupt_payload_lengths_dimensions_and_types_recompute_without_large_allocation() {
    let (_directory, source, cache, config) = setup(8192);
    let fresh = || {
        Ok(VideoFrame {
            pts: Time::ZERO,
            width: 1,
            height: 1,
            rgba: vec![20, 40, 60, 255],
        })
    };
    cache
        .thumbnail(&source, Time::ZERO, [320, 180], fresh)
        .unwrap();
    let key = cache
        .prepare(
            &source,
            Asset::Thumbnail {
                stream: None,
                at: Time::ZERO,
                size: [320, 180],
            },
            None,
        )
        .unwrap()
        .2;
    let path = storage::path(&config, &key);
    let original = std::fs::read(&path).unwrap();
    let count = u32::from_le_bytes(original[8..12].try_into().unwrap()) as usize;
    let header: serde_json::Value = serde_json::from_slice(&original[12..12 + count]).unwrap();
    let mut cases = Vec::new();
    let mut changed = header.clone();
    changed["length"] = serde_json::json!(u64::MAX);
    cases.push(changed);
    let mut changed = header.clone();
    changed["length"] = serde_json::json!(storage::MAX_PAYLOAD + 1);
    cases.push(changed);
    let mut changed = header.clone();
    changed["metadata"]["Thumbnail"]["width"] = serde_json::json!(u32::MAX);
    changed["metadata"]["Thumbnail"]["height"] = serde_json::json!(u32::MAX);
    cases.push(changed);
    let mut changed = header.clone();
    changed["metadata"] = serde_json::json!({"Waveform":{"buckets_per_second":100}});
    cases.push(changed);
    for changed in cases {
        let json = serde_json::to_vec(&changed).unwrap();
        let mut bytes = b"CTCACHE1".to_vec();
        bytes.extend((json.len() as u32).to_le_bytes());
        bytes.extend(json);
        bytes.extend([20, 40, 60, 255]);
        std::fs::write(&path, bytes).unwrap();
        let calls = AtomicUsize::new(0);
        let frame = cache
            .thumbnail(&source, Time::ZERO, [320, 180], || {
                calls.fetch_add(1, Ordering::Relaxed);
                fresh()
            })
            .unwrap();
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        assert_eq!(frame.rgba, [20, 40, 60, 255]);
    }
    let mut trailing = original;
    trailing.push(123);
    std::fs::write(&path, trailing).unwrap();
    let calls = AtomicUsize::new(0);
    cache
        .thumbnail(&source, Time::ZERO, [320, 180], || {
            calls.fetch_add(1, Ordering::Relaxed);
            fresh()
        })
        .unwrap();
    assert_eq!(
        calls.load(Ordering::Relaxed),
        1,
        "trailing data is not a valid cache record"
    );
}

#[test]
fn concurrent_reads_and_writes_preserve_stream_identity_and_byte_budget() {
    let (_directory, source, cache, config) = setup(1100);
    let workers: Vec<_> = (0..4)
        .map(|worker| {
            let cache = cache.clone();
            let source = source.clone();
            std::thread::spawn(move || {
                let mut seed = 17_u64 + worker;
                for _ in 0..32 {
                    seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                    let stream = (seed >> 32) as usize % 16;
                    let result = cache
                        .waveform(&source, stream, 100, || waveform(stream as u8))
                        .unwrap();
                    assert_eq!(result.peaks, vec![stream as u8; 100]);
                }
            })
        })
        .collect();
    for worker in workers {
        worker.join().unwrap();
    }
    let bytes: u64 = std::fs::read_dir(namespace_directory(&config.directory))
        .unwrap()
        .flatten()
        .map(|entry| entry.metadata().unwrap().len())
        .sum();
    assert!(
        bytes > 0 && bytes <= config.max_bytes,
        "settled cache: {bytes} bytes"
    );
}
