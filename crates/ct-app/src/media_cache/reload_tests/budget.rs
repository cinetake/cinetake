use super::*;
use serde::Serialize;
use std::{
    fs::{self, File, FileTimes},
    hash::{Hash, Hasher},
    time::{Duration, UNIX_EPOCH},
};

/// Frozen asset layout written by earlier releases. A variant's declaration index
/// is part of its hash, so old filenames must never come from the live enum.
#[derive(Serialize, Hash)]
#[allow(dead_code)]
enum FrozenAsset {
    Thumbnail {
        stream: Option<usize>,
        at: Time,
        size: [u32; 2],
    },
    Waveform {
        stream: usize,
        buckets: u32,
    },
    Proxy {
        stream: usize,
        profile: u32,
    },
}

/// Frozen v1 field order/types; do not derive the old filename from the new Key.
#[derive(Serialize, Hash)]
struct LegacyKey {
    source: PathBuf,
    bytes: u64,
    modified_ns: u128,
    asset: FrozenAsset,
}

/// Frozen v2 field order/types (`assets-v2` before rotated thumbnails).
#[derive(Serialize, Hash)]
struct FrozenKey {
    source: PathBuf,
    bytes: u64,
    modified_ns: u128,
    asset: FrozenAsset,
    revision: String,
}

fn frozen_waveform(fixture: &Fixture, stream: usize) -> (Key, FrozenAsset) {
    let stamp = Key::new(
        &fixture.source,
        Asset::PlacedWaveform {
            stream,
            buckets: 100,
        },
    )
    .unwrap();
    let asset = FrozenAsset::Waveform {
        stream,
        buckets: 100,
    };
    (stamp, asset)
}

fn frozen_record(directory: &Path, key: &impl Hash, json: serde_json::Value, value: u8) -> PathBuf {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hash);
    fs::create_dir_all(directory).unwrap();
    let path = directory.join(format!("{:016x}.ctcache", hash.finish()));
    let json = serde_json::to_vec(&json).unwrap();
    let mut bytes = b"CTCACHE1".to_vec();
    bytes.extend((json.len() as u32).to_le_bytes());
    bytes.extend(json);
    bytes.extend([value; 100]);
    fs::write(&path, bytes).unwrap();
    path
}

fn legacy_record(fixture: &Fixture, stream: usize, value: u8) -> PathBuf {
    let (stamp, asset) = frozen_waveform(fixture, stream);
    let key = LegacyKey {
        source: stamp.source,
        bytes: stamp.bytes,
        modified_ns: stamp.modified_ns,
        asset,
    };
    let json = serde_json::json!({"key": key,
        "metadata": {"Waveform": {"buckets_per_second": 100}}, "length": 100});
    frozen_record(
        &fixture.config.directory.join("assets-v1"),
        &key,
        json,
        value,
    )
}

/// A waveform written to `assets-v2` before rotated thumbnails existed.
fn frozen_v2_record(fixture: &Fixture, stream: usize, revision: &str, value: u8) -> PathBuf {
    let (stamp, asset) = frozen_waveform(fixture, stream);
    let key = FrozenKey {
        source: stamp.source,
        bytes: stamp.bytes,
        modified_ns: stamp.modified_ns,
        asset,
        revision: revision.to_owned(),
    };
    let json = serde_json::json!({"key": key,
        "metadata": {"Waveform": {"buckets_per_second": 100}}, "length": 100});
    frozen_record(
        &namespace_directory(&fixture.config.directory),
        &key,
        json,
        value,
    )
}

fn size(path: &Path) -> u64 {
    path.metadata().map_or(0, |metadata| metadata.len())
}

fn modified(path: &Path, seconds: u64) {
    if path.exists() {
        File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_times(FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_secs(seconds)))
            .unwrap();
    }
}

#[test]
fn legacy_records_count_toward_budget_but_are_never_fresh_reads() {
    let fixture = Fixture::new();
    let legacy = legacy_record(&fixture, 1, 7);
    let cache = fixture.cache();
    let actual = cache
        .waveform(&fixture.source, 1, 100, || waveform(9))
        .unwrap();
    let reopened = fixture.cache();
    let saved = reopened
        .waveform(&fixture.source, 1, 100, || {
            panic!("current identity persisted")
        })
        .unwrap();
    assert!(
        legacy.exists(),
        "large budget need not delete an old owned record immediately"
    );
    assert_eq!((actual.peaks[0], saved.peaks[0]), (9, 9));
}

#[test]
fn earlier_v2_waveforms_count_toward_budget_and_are_recomputed() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    // The record carries the source's current revision: only its asset is old.
    let revision = cache
        .prepare(
            &fixture.source,
            Asset::PlacedWaveform {
                stream: 1,
                buckets: 100,
            },
            None,
        )
        .unwrap()
        .2
        .revision;
    let old = frozen_v2_record(&fixture, 1, &revision, 7);
    let owned = storage::owned_assets(&fixture.config).unwrap();
    assert!(
        owned
            .iter()
            .any(|(_, path, bytes)| *path == old && *bytes == size(&old)),
        "the old record is owned: {owned:?}"
    );
    // Peaks from before gap-aware placement are never fresh reads.
    let actual = cache
        .waveform(&fixture.source, 1, 100, || waveform(9))
        .unwrap();
    assert_eq!(actual.peaks[0], 9);
    assert!(old.exists(), "a large budget keeps the old record for now");
    let mut limited = fixture.config.clone();
    limited.max_bytes = 0;
    storage::prune(&limited).unwrap();
    assert!(!old.exists(), "the old record is evicted with the others");
}

#[test]
fn settled_budget_counts_v1_v2_and_revision_bytes_and_preserves_foreign_files() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    cache
        .waveform(&fixture.source, 1, 100, || waveform(9))
        .unwrap();
    let key = cache
        .prepare(
            &fixture.source,
            Asset::PlacedWaveform {
                stream: 1,
                buckets: 100,
            },
            None,
        )
        .unwrap()
        .2;
    let current = storage::path(&fixture.config, &key);
    let marker = fixture.revision_path();
    let legacy = legacy_record(&fixture, 44, 7);
    modified(&legacy, 1_000);
    modified(&marker, 2_000);
    modified(&current, 3_000);
    let v1_foreign = fixture.config.directory.join("assets-v1/foreign.ctcache");
    let current_foreign = namespace_directory(&fixture.config.directory).join("foreign.ctrevision");
    fs::write(&v1_foreign, vec![17; 4096]).unwrap();
    fs::write(&current_foreign, b"not an owned source revision").unwrap();
    let mut limited = fixture.config.clone();
    // Omitting metadata from accounting would incorrectly retain all three.
    limited.max_bytes = size(&legacy) + size(&current);
    storage::prune(&limited).unwrap();
    let retained = size(&legacy) + size(&marker) + size(&current);
    assert!(
        retained <= limited.max_bytes,
        "settled owned records use {retained} > {} bytes",
        limited.max_bytes
    );
    assert!(
        !legacy.exists(),
        "oldest recognized v1 record must participate in eviction"
    );
    assert!(
        current.exists(),
        "the newest current asset fits this fixture budget"
    );
    assert_eq!(fs::read(v1_foreign).unwrap(), vec![17; 4096]);
    assert_eq!(
        fs::read(current_foreign).unwrap(),
        b"not an owned source revision"
    );
}

#[test]
fn wrong_legacy_filename_and_unrecognized_envelopes_are_not_owned_for_eviction() {
    let fixture = Fixture::new();
    let original = legacy_record(&fixture, 1, 7);
    let moved = original.with_file_name("0000000000000000.ctcache");
    assert_ne!(original, moved, "fixture wrong filename");
    fs::rename(original, &moved).unwrap();
    let bytes = fs::read(&moved).unwrap();
    let mut limited = fixture.config.clone();
    limited.max_bytes = 0;
    storage::prune(&limited).unwrap();
    assert_eq!(fs::read(moved).unwrap(), bytes);
}

#[test]
fn zero_and_tiny_budgets_compute_without_leaving_revision_or_asset_records() {
    for limit in [0, 1, 64] {
        let mut fixture = Fixture::new();
        fixture.config.max_bytes = limit;
        let cache = fixture.cache();
        let ticket = cache.refresh_ticket(&fixture.source);
        let first = cache
            .waveform_with_ticket(&fixture.source, 1, 100, Some(&ticket), || waveform(7))
            .unwrap();
        let second = cache
            .waveform(&fixture.source, 1, 100, || waveform(9))
            .unwrap();
        let files: usize = ["assets-v1", "assets-v2"]
            .into_iter()
            .map(|name| {
                fs::read_dir(fixture.config.directory.join(name))
                    .map_or(0, |entries| entries.count())
            })
            .sum();
        assert_eq!((first.peaks[0], second.peaks[0]), (7, 9), "budget {limit}");
        assert_eq!(
            files, 0,
            "budget {limit} cannot fit metadata; temporary files must be gone"
        );
    }
}
