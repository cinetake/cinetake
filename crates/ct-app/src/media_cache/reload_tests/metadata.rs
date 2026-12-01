use super::*;
use std::fs;

fn envelope(source: &Path, token: &str) -> Vec<u8> {
    let json = serde_json::to_vec(&serde_json::json!({"source": source, "token": token})).unwrap();
    let mut bytes = b"CTREV001".to_vec();
    bytes.extend((json.len() as u32).to_le_bytes());
    bytes.extend(json);
    bytes
}

fn rejects_without_replacing(fixture: &Fixture, bytes: &[u8]) {
    let marker = fixture.revision_path();
    fs::create_dir_all(marker.parent().unwrap()).unwrap();
    fs::write(&marker, bytes).unwrap();
    let cache = fixture.cache();
    let first = cache
        .waveform(&fixture.source, 1, 100, || waveform(7))
        .unwrap();
    let second = cache
        .waveform(&fixture.source, 1, 100, || waveform(9))
        .unwrap();
    let ticket = cache.refresh_ticket(&fixture.source);
    let refreshed = cache
        .waveform_with_ticket(&fixture.source, 1, 100, Some(&ticket), || waveform(11))
        .unwrap();
    assert_eq!(
        fs::read(marker).unwrap(),
        bytes,
        "unverified metadata is never overwritten"
    );
    assert_eq!(
        (first.peaks[0], second.peaks[0], refreshed.peaks[0]),
        (7, 9, 11),
        "invalid metadata disables caching"
    );
}

#[test]
fn revision_identity_is_checked_in_addition_to_its_hashed_filename() {
    let fixture = Fixture::new();
    let other = fixture.source.with_file_name("other.bin");
    fs::write(&other, b"other owned test source").unwrap();
    let bytes = envelope(&other.canonicalize().unwrap(), "abcdefghijklmnopqrstuvwx");
    // A valid envelope for another identity in this source's lookup location is
    // not permission to read assets or replace its metadata. This does not claim
    // that the fixture constructs a real DefaultHasher collision.
    rejects_without_replacing(&fixture, &bytes);
}

#[test]
fn malformed_bounded_revision_metadata_is_preserved_and_never_cached() {
    for case in 0..5 {
        let fixture = Fixture::new();
        let source = fixture.source.canonicalize().unwrap();
        let mut bytes = match case {
            0 => envelope(&source, "short"),
            1 => envelope(&source, "abcdefghijklmnopqrstuvw/"),
            _ => envelope(&source, "abcdefghijklmnopqrstuvwx"),
        };
        match case {
            2 => bytes[8..12].copy_from_slice(&(64_u32 * 1024 + 1).to_le_bytes()),
            3 => bytes.push(42),
            4 => {
                bytes.pop();
            }
            _ => {}
        }
        rejects_without_replacing(&fixture, &bytes);
    }
}

#[test]
fn prepared_ticket_bypasses_new_cache_configuration_instead_of_rotating_it() {
    let fixture = Fixture::new();
    let cache = fixture.cache();
    let ticket = cache.refresh_ticket(&fixture.source);
    cache
        .waveform_with_ticket(&fixture.source, 1, 100, Some(&ticket), || waveform(7))
        .unwrap();
    let mut other_config = fixture.config.clone();
    other_config.directory = fixture.config.directory.join("other");
    let other = Fixture::configured(&other_config);
    other
        .waveform(&fixture.source, 1, 100, || waveform(3))
        .unwrap();
    let marker = revision::path(&other_config, &fixture.source.canonicalize().unwrap());
    let original = fs::read(&marker).ok(); // Stage 01 intentionally has no marker.
    cache.configure(Some(other_config));
    let result = cache.waveform_with_ticket(&fixture.source, 1, 100, Some(&ticket), || waveform(9));
    let preserved = other.waveform(&fixture.source, 1, 100, || waveform(42));
    let after = fs::read(&marker).ok();
    // Disable future delayed prune work, then let any already-admitted prune
    // release writes before this fixture's directory is removed.
    cache.configure(None);
    drop(cache.writes.lock().unwrap());
    assert_eq!(result.unwrap().peaks[0], 9);
    assert_eq!(preserved.unwrap().peaks[0], 3);
    assert_eq!(after, original);
}
