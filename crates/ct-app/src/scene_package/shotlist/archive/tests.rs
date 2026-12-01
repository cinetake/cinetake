use super::*;
use std::io::{Cursor, Write};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

fn package(items: &[(&str, &[u8])], deflate: bool) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(if deflate {
        CompressionMethod::Deflated
    } else {
        CompressionMethod::Stored
    });
    for (name, bytes) in items {
        if name.ends_with('/') {
            writer
                .add_directory(
                    *name,
                    SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
                )
                .unwrap();
        } else {
            writer.start_file(*name, options).unwrap();
            writer.write_all(bytes).unwrap();
        }
    }
    writer.finish().unwrap().into_inner()
}

#[cfg(windows)]
fn minimal(payload: Option<&[u8]>) -> Vec<u8> {
    let mut value = serde_json::json!({
        "format":"scene-package", "version":"1.0", "requiredFeatures":[], "optionalFeatures":[],
        "kind":"shotlist", "id":"pkg_owned", "createdAt":"2026-11-11T12:00:00Z",
        "generator":{"name":"Cinetake generated test","version":"1"},
        "origin":{"projectRef":"prj_owned","revision":"r1"},
        "canvas":{"width":160,"height":90,"frameRate":{"num":30,"den":1},"sampleRate":48000},
        "files":[], "shots":[{"id":"shot_owned","order":1,"revision":"s1","title":"<b>literal</b>","instruction":"Do not execute file contents."}]
    });
    if let Some(bytes) = payload {
        value["files"] = serde_json::json!([{"path":"media/reference.png","bytes":bytes.len(),"sha256":format!("{:x}",Sha256::digest(bytes))}]);
        value["media"] = serde_json::json!([{"id":"still_owned","kind":"image","path":"media/reference.png","width":16,"height":16,"hasAlpha":false,"provenance":{"status":"unknown","reasons":[]},"rights":{"redistributable":false,"license":"undeclared","source":"Generated test data"}}]);
        value["shots"][0]["referenceMediaId"] = "still_owned".into();
    }
    serde_json::to_vec(&value).unwrap()
}

#[test]
fn structural_paths_cover_explicit_ancestors_and_file_directory_collisions() {
    for (items, code) in [
        (vec![("A/x/", &b""[..]), ("a/y/", &b""[..])], "ZIP-024"),
        (
            vec![
                ("manifest.json", &b"{}"[..]),
                ("manifest.json/x/", &b""[..]),
            ],
            "ZIP-025",
        ),
        (vec![("CON.txt", &b"x"[..])], "ZIP-022"),
    ] {
        let bytes = package(&items, false);
        let error = structure::read(
            &mut Cursor::new(&bytes),
            bytes.len() as u64,
            &AtomicBool::new(false),
        )
        .unwrap_err();
        assert_eq!(error.issues[0].code, code);
    }
    let bytes = package(
        &[("media/", b""), ("manifest.json", b"{}"), ("media/a", b"x")],
        false,
    );
    assert_eq!(
        structure::read(
            &mut Cursor::new(&bytes),
            bytes.len() as u64,
            &AtomicBool::new(false)
        )
        .unwrap()
        .len(),
        3
    );
}

#[test]
fn deflate_requires_exact_end_size_and_crc_and_can_cancel() {
    let bytes = b"123456789";
    let mut crc = payload::Crc32::new();
    crc.update(bytes);
    assert_eq!(crc.finish(), 0xcbf4_3926);
    let packed = package(&[("manifest.json", bytes)], true);
    let mut entry = structure::read(
        &mut Cursor::new(&packed),
        packed.len() as u64,
        &AtomicBool::new(false),
    )
    .unwrap()
    .remove(0);
    let mut actual = Vec::new();
    payload::consume(
        &mut Cursor::new(&packed),
        &entry,
        &AtomicBool::new(false),
        |p| actual.extend_from_slice(p),
    )
    .unwrap();
    assert_eq!(actual, bytes);
    entry.size -= 1;
    let error = payload::consume(
        &mut Cursor::new(&packed),
        &entry,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap_err();
    assert_eq!(error.issues[0].code, "ZIP-064");
    entry.size += 1;
    entry.crc ^= 1;
    assert_eq!(
        payload::consume(
            &mut Cursor::new(&packed),
            &entry,
            &AtomicBool::new(false),
            |_| {}
        )
        .unwrap_err()
        .issues[0]
            .code,
        "ZIP-065"
    );
    entry.crc ^= 1;
    entry.compressed += 1; // Includes one byte of the following central directory.
    assert_eq!(
        payload::consume(
            &mut Cursor::new(&packed),
            &entry,
            &AtomicBool::new(false),
            |_| {}
        )
        .unwrap_err()
        .issues[0]
            .code,
        "ZIP-066"
    );
    assert_eq!(
        payload::consume(
            &mut Cursor::new(&packed),
            &entry,
            &AtomicBool::new(true),
            |_| {}
        )
        .unwrap_err()
        .issues[0]
            .code,
        "CANCELLED"
    );
}

#[test]
fn zip64_streaming_descriptor_and_central_sentinels_resolve_exactly() {
    let bytes = streaming_zip64();
    let entries = structure::read(
        &mut Cursor::new(&bytes),
        bytes.len() as u64,
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!((entries[0].size, entries[0].compressed), (2, 2));
    let mut actual = Vec::new();
    payload::consume(
        &mut Cursor::new(&bytes),
        &entries[0],
        &AtomicBool::new(false),
        |p| actual.extend_from_slice(p),
    )
    .unwrap();
    assert_eq!(actual, b"{}");
    let mut bad = bytes.clone();
    let descriptor = entries[0].data as usize + 2;
    bad[descriptor + 4] ^= 1;
    assert_eq!(
        structure::read(
            &mut Cursor::new(&bad),
            bad.len() as u64,
            &AtomicBool::new(false)
        )
        .unwrap_err()
        .issues[0]
            .code,
        "ZIP-041"
    );
}

fn streaming_zip64() -> Vec<u8> {
    fn w16(b: &mut Vec<u8>, n: u16) {
        b.extend(n.to_le_bytes());
    }
    fn w32(b: &mut Vec<u8>, n: u32) {
        b.extend(n.to_le_bytes());
    }
    fn w64(b: &mut Vec<u8>, n: u64) {
        b.extend(n.to_le_bytes());
    }
    let name = b"manifest.json";
    let mut crc = payload::Crc32::new();
    crc.update(b"{}");
    let crc = crc.finish();
    let mut b = Vec::new();
    w32(&mut b, 0x04034b50);
    for n in [45, 8, 0, 0, 0] {
        w16(&mut b, n);
    }
    w32(&mut b, 0);
    w32(&mut b, u32::MAX);
    w32(&mut b, u32::MAX);
    w16(&mut b, name.len() as u16);
    w16(&mut b, 20);
    b.extend(name);
    w16(&mut b, 1);
    w16(&mut b, 16);
    w64(&mut b, 0);
    w64(&mut b, 0);
    b.extend(b"{}");
    w32(&mut b, 0x08074b50);
    w32(&mut b, crc);
    w64(&mut b, 2);
    w64(&mut b, 2);
    let central = b.len() as u64;
    w32(&mut b, 0x02014b50);
    for n in [45, 45, 8, 0, 0, 0] {
        w16(&mut b, n);
    }
    w32(&mut b, crc);
    w32(&mut b, u32::MAX);
    w32(&mut b, u32::MAX);
    for n in [name.len() as u16, 20, 0, 0, 0] {
        w16(&mut b, n);
    }
    w32(&mut b, 0);
    w32(&mut b, 0);
    b.extend(name);
    w16(&mut b, 1);
    w16(&mut b, 16);
    w64(&mut b, 2);
    w64(&mut b, 2);
    let end = b.len() as u64;
    let central_size = end - central;
    w32(&mut b, 0x06064b50);
    w64(&mut b, 44);
    w16(&mut b, 45);
    w16(&mut b, 45);
    w32(&mut b, 0);
    w32(&mut b, 0);
    w64(&mut b, 1);
    w64(&mut b, 1);
    w64(&mut b, central_size);
    w64(&mut b, central);
    w32(&mut b, 0x07064b50);
    w32(&mut b, 0);
    w64(&mut b, end);
    w32(&mut b, 1);
    w32(&mut b, 0x06054b50);
    for n in [0, 0, 1, 1] {
        w16(&mut b, n);
    }
    w32(&mut b, central_size as u32);
    w32(&mut b, central as u32);
    w16(&mut b, 0);
    b
}

#[cfg(windows)]
#[test]
fn actual_read_hashes_but_never_decodes_reference_still_and_pins_review() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("owned.scenepkg");
    let payload = b"#EXTM3U\nfile:///not-opened-by-this-reader\n";
    let json = minimal(Some(payload));
    let bytes = package(
        &[("manifest.json", &json), ("media/reference.png", payload)],
        true,
    );
    std::fs::write(&path, &bytes).unwrap();
    let admitted = read(&path, &AtomicBool::new(false), |_| {}).unwrap_or_else(|r| panic!("{r:?}"));
    assert!(admitted.manifest.report.accepted);
    admitted.verify(&AtomicBool::new(false)).unwrap();
    assert!(std::fs::OpenOptions::new().write(true).open(&path).is_err());
    assert!(std::fs::remove_file(&path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(
        admitted.verify(&AtomicBool::new(true)).unwrap_err().issues[0].code,
        "CANCELLED"
    );
    drop(admitted);
    assert!(std::fs::OpenOptions::new().write(true).open(&path).is_ok());
}

#[cfg(windows)]
#[test]
fn kind_manifest_refusal_precedes_unlisted_payload_and_wrong_hash_preserves_input() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("owned.scenepkg");
    let mut value: serde_json::Value = serde_json::from_slice(&minimal(None)).unwrap();
    value["kind"] = "recording".into();
    let wrong_kind = serde_json::to_vec(&value).unwrap();
    let bytes = package(
        &[("manifest.json", &wrong_kind), ("unlisted.bin", b"data")],
        false,
    );
    std::fs::write(&path, &bytes).unwrap();
    let report = match read(&path, &AtomicBool::new(false), |_| {}) {
        Err(report) => report,
        Ok(_) => panic!("wrong kind admitted"),
    };
    assert!(report.issues.iter().any(|i| i.code == "PRF-001"));
    assert!(!report.issues.iter().any(|i| i.code.starts_with("ZIP-07")));
    let mut value: serde_json::Value = serde_json::from_slice(&minimal(Some(b"literal"))).unwrap();
    value["files"][0]["sha256"] = "00".repeat(32).into();
    let wrong_hash = serde_json::to_vec(&value).unwrap();
    let bytes = package(
        &[
            ("manifest.json", &wrong_hash),
            ("media/reference.png", b"literal"),
        ],
        false,
    );
    std::fs::write(&path, &bytes).unwrap();
    let report = match read(&path, &AtomicBool::new(false), |_| {}) {
        Err(report) => report,
        Ok(_) => panic!("wrong hash admitted"),
    };
    assert!(report.issues.iter().any(|i| i.code == "ZIP-073"));
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    let report = match read(&path, &AtomicBool::new(true), |_| {}) {
        Err(report) => report,
        Ok(_) => panic!("cancel admitted"),
    };
    assert_eq!(report.issues[0].code, "CANCELLED");
}
