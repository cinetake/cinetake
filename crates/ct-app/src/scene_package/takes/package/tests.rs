//! Generated literal payloads prove packaging, not MP4 decoding or capture.
use super::*;
use std::{
    fs,
    io::{Cursor, Read, Seek, Write},
    sync::atomic::Ordering,
};

fn spec() -> Spec {
    Spec {
        package_id: "pkg_owned_b4".into(),
        created_at: "2026-11-11T14:15:16+01:00".into(),
        generator_name: "Owned package fixture".into(),
        generator_version: "1".into(),
        language: Some("de".into()),
        based_on: BasedOn {
            package_id: "pkg_original_shotlist".into(),
            project_ref: "project_A".into(),
            revision: "opaque:41.a".into(),
        },
    }
}
struct Fixture {
    store: store::Store,
    root: tempfile::TempDir,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("store");
        fs::create_dir(&path).unwrap();
        Self {
            store: store::Store::initialize(&path).unwrap(),
            root,
        }
    }
    fn take(&self, key: u8, number: u64, bytes: &[u8]) -> Take {
        self.take_with_metadata(key, number, bytes, manifest::tests::example().media)
    }
    fn take_with_metadata(
        &self,
        key: u8,
        number: u64,
        bytes: &[u8],
        metadata: RecordingMetadata,
    ) -> Take {
        let source = self.root.path().join(format!("input-{key}.mp4"));
        fs::write(&source, bytes).unwrap();
        let artifact = self
            .store
            .publish(&[key; 32], &source, metadata, &AtomicBool::new(false))
            .unwrap();
        Take {
            assignment: Assignment {
                id: format!("take_{key}"),
                shot_id: "shot_1".into(),
                shot_revision: "recorded-revision:1".into(),
                number,
                version: 1,
                preferred: false,
                recorded_at: "2026-11-06T09:01:10+01:00".into(),
            },
            artifact,
            rights: Rights::default(),
            provenance: Provenance::default(),
            license: None,
        }
    }
}

fn hash_literal(text: &str) -> [u8; 32] {
    std::array::from_fn(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).unwrap())
}

#[test]
fn basic_digest_matches_two_independent_b4_literal_vectors() {
    // Data only from Spec61d00ee takes-b4-export-1, not its hash implementation.
    for (media, take) in [
        (
            "58ae4bb457a33bd32f0da371eb582fdbe9e7e56fd452ccb3f2f10f9d2e808173",
            "37aefacfeba6ca357cfc7e2178bdd186c836b2f0a5dd45437bdb08d910df4210",
        ),
        (
            "7779dd7b5538d20a1b6686dac2f5f43e00e69b72f10a054877988d056c450e5a",
            "0b6b9d426002c52fb9263d4b7632326e597372d719cb9ab7b409eda11d9e6b21",
        ),
    ] {
        assert_eq!(content_hash(hash_literal(media)), hash_literal(take));
    }
}

#[test]
fn kept_media_and_shared_literal_license_are_exact_and_declarations_are_not_content() {
    let f = Fixture::new();
    let a_bytes = b"generated take A, not a codec fixture";
    let b_bytes = b"generated take B, different bytes";
    let license =
        "\u{feff}Literal <b>licence</b>\r\nStraße — source publication is separate.\r\n".as_bytes();
    let mut a = f.take(1, 1, a_bytes);
    let mut old_format = manifest::tests::example().media;
    old_format.width = 320;
    old_format.height = 180;
    old_format.frame_rate = manifest::FrameRate { num: 24, den: 1 };
    let mut b = f.take_with_metadata(2, 4, b_bytes, old_format.clone());
    // Gaps and retained old formats are legal; this writer does not re-encode.
    a.assignment.version = 2;
    b.assignment.preferred = true;
    for take in [&mut a, &mut b] {
        take.rights.license_attached = true;
        take.rights.license = "Literal custom declaration".into();
        take.rights.redistributable = false;
        take.license = Some(license.to_vec());
    }
    let mut ready = prepare(spec(), vec![a, b]).unwrap();
    let original = ready.manifest_bytes().to_vec();
    let root: serde_json::Value = serde_json::from_slice(&original).unwrap();
    assert_eq!(root["kind"], "takes");
    assert_eq!(root["basedOn"]["revision"], "opaque:41.a");
    assert_eq!(root["takes"][0]["shotRevision"], "recorded-revision:1");
    assert_eq!(root["takes"][0]["recordedAt"], "2026-11-06T09:01:10+01:00");
    assert_eq!(root["takes"][0]["version"], 2);
    assert_eq!(root["takes"][1]["take"], 4);
    assert_eq!(root["takes"][1]["preferred"], true);
    assert_eq!(root["media"][0]["width"], 160);
    assert_eq!(root["media"][1]["width"], 320);
    assert_eq!(
        root["media"][1]["frameRate"],
        serde_json::json!({"num":24,"den":1})
    );
    assert_eq!(ready.summaries()[1].metadata, old_format);
    assert!(root.get("disclosure").is_none());
    assert!(root.get("canvas").is_none());
    for take in root["takes"].as_array().unwrap() {
        assert!(take.get("webcam").is_none());
        assert!(take.get("transcript").is_none());
    }
    assert_eq!(root["files"].as_array().unwrap().len(), 3);
    assert_eq!(
        root["media"][0]["rights"]["licensePath"],
        root["media"][1]["rights"]["licensePath"]
    );
    assert_eq!(
        root["media"][0]["provenance"],
        serde_json::json!({"status":"unknown","reasons":[]})
    );
    let mut bytes = Cursor::new(Vec::new());
    stream::write_archive(&mut bytes, &mut ready, &AtomicBool::new(false)).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes.into_inner())).unwrap();
    assert_eq!(zip.len(), 4);
    for (path, expected) in [
        ("takes/take-0000.mp4", &a_bytes[..]),
        ("takes/take-0001.mp4", &b_bytes[..]),
        ("licenses/license-0000.txt", license),
        ("manifest.json", original.as_slice()),
    ] {
        let mut actual = Vec::new();
        zip.by_name(path).unwrap().read_to_end(&mut actual).unwrap();
        assert_eq!(actual, expected, "{path}");
    }
    assert_eq!(
        ready.summaries()[0].content_hash,
        content_hash(Sha256::digest(a_bytes).into())
    );
    assert_eq!(
        fs::read(f.root.path().join("input-1.mp4")).unwrap(),
        a_bytes
    );
    assert_eq!(
        fs::read(f.root.path().join("input-2.mp4")).unwrap(),
        b_bytes
    );
}

#[test]
fn conflicting_current_assignments_dates_and_attachment_declarations_refuse() {
    for case in 0..7 {
        let f = Fixture::new();
        let a = f.take(1, 1, b"A");
        let mut b = f.take(2, 2, b"B");
        let mut a = a;
        match case {
            0 => b.assignment.id = a.assignment.id.clone(),
            1 => b.assignment.number = 1,
            2 => {
                a.assignment.preferred = true;
                b.assignment.preferred = true;
            }
            3 => b.assignment.version = manifest::MAX_SAFE + 1,
            4 => b.assignment.shot_revision = "bad\nrevision".into(),
            5 => b.assignment.recorded_at = "2026-02-30T09:01:10Z".into(),
            _ => b.rights.license_attached = true,
        }
        assert!(prepare(spec(), vec![a, b]).is_err(), "case {case}");
        assert_eq!(fs::read(f.root.path().join("input-1.mp4")).unwrap(), b"A");
        assert_eq!(fs::read(f.root.path().join("input-2.mp4")).unwrap(), b"B");
    }
}

#[test]
fn cancellation_during_streaming_stops_without_changing_retained_inputs() {
    struct Cancelling<'a> {
        bytes: Cursor<Vec<u8>>,
        cancel: &'a AtomicBool,
    }
    impl Write for Cancelling<'_> {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let n = self.bytes.write(bytes)?;
            self.cancel.store(true, Ordering::Release);
            Ok(n)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    impl Seek for Cancelling<'_> {
        fn seek(&mut self, pos: std::io::SeekFrom) -> io::Result<u64> {
            self.bytes.seek(pos)
        }
    }
    let f = Fixture::new();
    let mut prepared = prepare(spec(), vec![f.take(1, 1, b"literal A")]).unwrap();
    let cancel = AtomicBool::new(false);
    let mut target = Cancelling {
        bytes: Cursor::new(Vec::new()),
        cancel: &cancel,
    };
    assert_eq!(
        stream::write_archive(&mut target, &mut prepared, &cancel)
            .unwrap_err()
            .kind(),
        io::ErrorKind::Interrupted
    );
    assert_eq!(
        fs::read(f.root.path().join("input-1.mp4")).unwrap(),
        b"literal A"
    );
}

#[cfg(windows)]
#[test]
fn publication_has_exact_commit_outcome_no_clobber_cancel_and_digest_refusal() {
    let f = Fixture::new();
    let mut prepared = prepare(spec(), vec![f.take(1, 1, b"retained A")]).unwrap();
    let destination = f.root.path().join("export.scenepkg");
    let cancel = AtomicBool::new(true);
    assert!(
        matches!(publish(&destination, &mut prepared, &cancel), Outcome::NotPublished(e) if e.kind()==io::ErrorKind::Interrupted)
    );
    assert!(!destination.exists());
    cancel.store(false, Ordering::Release);
    prepared.summaries[0].media.sha256[0] ^= 1;
    assert!(matches!(
        publish(&destination, &mut prepared, &cancel),
        Outcome::NotPublished(_)
    ));
    assert!(!destination.exists());
    prepared.summaries[0].media.sha256[0] ^= 1;
    let receipt = match publish(&destination, &mut prepared, &cancel) {
        Outcome::Published(receipt) => receipt,
        Outcome::NotPublished(error) => panic!("{error}"),
    };
    cancel.store(true, Ordering::Release);
    let published = fs::read(&destination).unwrap();
    assert_eq!(receipt.archive_bytes, published.len() as u64);
    assert_eq!(
        receipt.archive_sha256,
        <[u8; 32]>::from(Sha256::digest(&published))
    );
    assert_eq!(receipt.manifest_sha256, prepared.manifest_sha256());
    cancel.store(false, Ordering::Release);
    assert!(matches!(
        publish(&destination, &mut prepared, &cancel),
        Outcome::NotPublished(_)
    ));
    assert_eq!(fs::read(&destination).unwrap(), published);
    assert!(!fs::read_dir(f.root.path()).unwrap().any(|e| {
        e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".ct-render-")
    }));
}
