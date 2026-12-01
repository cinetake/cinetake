use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "tests/bounds.rs"]
mod bounds;

fn waveform(value: u8) -> Result<Waveform, String> {
    Ok(Waveform {
        buckets_per_second: 100,
        peaks: vec![value; 100],
    })
}
fn setup(limit: u64) -> (tempfile::TempDir, PathBuf, MediaCache, CacheConfig) {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.mkv");
    std::fs::write(&source, b"source stamp").unwrap();
    let config = CacheConfig {
        directory: dir.path().join("cache"),
        max_bytes: limit,
    };
    let cache = MediaCache::default();
    cache.configure(Some(config.clone()));
    (dir, source, cache, config)
}

#[test]
fn disk_hit_survives_new_instance_and_stream_or_media_change_misses() {
    let (_dir, path, cache, config) = setup(8192);
    cache.waveform(&path, 1, 100, || waveform(7)).unwrap();
    let reopened = MediaCache::default();
    reopened.configure(Some(config));
    assert_eq!(
        reopened
            .waveform(&path, 1, 100, || panic!("disk hit"))
            .unwrap()
            .peaks[0],
        7
    );
    assert_eq!(
        reopened
            .waveform(&path, 2, 100, || waveform(8))
            .unwrap()
            .peaks[0],
        8
    );
    std::fs::write(&path, b"a different source stamp").unwrap();
    assert_eq!(
        reopened
            .waveform(&path, 1, 100, || waveform(9))
            .unwrap()
            .peaks[0],
        9
    );
}

#[test]
fn thumbnail_roundtrip_keeps_pixels_geometry_and_pts() {
    let (_dir, path, cache, _) = setup(8192);
    let at = Time::from_seconds(1.5);
    cache
        .thumbnail(&path, at, [320, 180], || {
            Ok(VideoFrame {
                width: 2,
                height: 1,
                pts: at,
                rgba: vec![1, 2, 3, 4, 5, 6, 7, 8],
            })
        })
        .unwrap();
    let frame = cache
        .thumbnail(&path, at, [320, 180], || panic!("disk hit"))
        .unwrap();
    assert_eq!((frame.width, frame.height, frame.pts), (2, 1, at));
    assert_eq!(frame.rgba, [1, 2, 3, 4, 5, 6, 7, 8]);
}

#[test]
fn corrupt_or_oversized_payload_is_a_miss_without_reading_unbounded_data() {
    let (_dir, path, cache, config) = setup(8192);
    cache.waveform(&path, 1, 100, || waveform(7)).unwrap();
    let key = cache
        .prepare(
            &path,
            Asset::PlacedWaveform {
                stream: 1,
                buckets: 100,
            },
            None,
        )
        .unwrap()
        .2;
    let cached = storage::path(&config, &key);
    let mut bytes = std::fs::read(&cached).unwrap();
    bytes.truncate(bytes.len() - 1);
    std::fs::write(&cached, bytes).unwrap();
    assert_eq!(
        cache.waveform(&path, 1, 100, || waveform(8)).unwrap().peaks[0],
        8
    );
    std::fs::write(&cached, b"CTCACHE1\xff\xff\xff\xff").unwrap();
    let calls = AtomicUsize::new(0);
    cache
        .waveform(&path, 1, 100, || {
            calls.fetch_add(1, Ordering::Relaxed);
            waveform(9)
        })
        .unwrap();
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert_eq!(
        std::fs::read(cached).unwrap(),
        b"CTCACHE1\xff\xff\xff\xff",
        "unverified files are not overwritten"
    );
}

#[test]
fn byte_budget_evicts_only_verified_owned_records() {
    let (_dir, path, cache, config) = setup(900);
    let directory = namespace_directory(&config.directory);
    std::fs::create_dir_all(&directory).unwrap();
    let foreign = directory.join("1234567890abcdef.ctcache");
    std::fs::write(&foreign, vec![42; 2048]).unwrap();
    for stream in 0..8 {
        cache
            .waveform(&path, stream, 100, || waveform(stream as u8))
            .unwrap();
    }
    let size: u64 = std::fs::read_dir(directory)
        .unwrap()
        .flatten()
        .filter(|entry| entry.path() != foreign)
        .map(|entry| entry.metadata().unwrap().len())
        .sum();
    assert!(size > 0 && size <= config.max_bytes);
    assert_eq!(std::fs::read(foreign).unwrap(), vec![42; 2048]);
}

#[test]
fn reconfiguration_while_computing_does_not_publish_stale_cache_entry() {
    let (_dir, path, cache, config) = setup(8192);
    let other = CacheConfig {
        directory: config.directory.join("new"),
        max_bytes: 8192,
    };
    let key = cache
        .prepare(
            &path,
            Asset::PlacedWaveform {
                stream: 1,
                buckets: 100,
            },
            None,
        )
        .unwrap()
        .2;
    cache
        .waveform(&path, 1, 100, || {
            cache.configure(Some(other));
            waveform(7)
        })
        .unwrap();
    assert!(!storage::path(&config, &key).exists());
    assert_eq!(
        cache.waveform(&path, 1, 100, || waveform(8)).unwrap().peaks[0],
        8
    );
}

#[test]
fn reconfiguring_cache_does_not_wait_for_started_publication_io() {
    use std::time::Duration;
    let (_directory, _source, cache, config) = setup(8192);
    let epoch = cache.config.lock().unwrap().epoch;
    let (entered, started) = std::sync::mpsc::channel();
    let (release, blocked) = std::sync::mpsc::channel();
    let publishing = cache.clone();
    let publisher = std::thread::spawn(move || {
        publishing.publish_current(epoch, || {
            entered.send(()).unwrap();
            blocked.recv().unwrap();
            Ok(())
        })
    });
    started.recv_timeout(Duration::from_secs(2)).unwrap();
    let (updated, received) = std::sync::mpsc::channel();
    let updating = cache.clone();
    let updater = std::thread::spawn(move || {
        updating.configure(Some(CacheConfig {
            directory: config.directory.join("next"),
            max_bytes: 4096,
        }));
        updated.send(()).unwrap();
    });
    let responsive = received.recv_timeout(Duration::from_secs(1)).is_ok();
    // Always unblock and join, also when the responsiveness assertion fails.
    release.send(()).unwrap();
    assert!(publisher.join().unwrap().unwrap());
    updater.join().unwrap();
    assert!(
        responsive,
        "configuration must finish while the publication I/O barrier is still closed"
    );
}
