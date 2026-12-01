use super::super::manifest::tests::example;
use super::*;
use std::io::Cursor;

fn source(owned: &Path, bytes: &[u8]) -> File {
    let path = owned.join("retained.mp4");
    std::fs::write(&path, bytes).unwrap();
    File::open(path).unwrap()
}

#[test]
fn publication_contains_only_exact_render_license_and_literal_manifest() {
    let owned = tempfile::tempdir().unwrap();
    // This tests archive/inventory ownership, not the validity of an MP4 codec.
    let bytes = b"owned synthetic archive fixture, not a media acceptance claim";
    let mut video = source(owned.path(), bytes);
    let license_bytes = "Author’s permission\r\n<b>literal text</b>\n".as_bytes();
    let license_path = owned.path().join("declared.txt");
    std::fs::write(&license_path, license_bytes).unwrap();
    let mut license = File::open(&license_path).unwrap();
    let mut spec = example();
    spec.rights.license_attached = true;
    let output = owned.path().join("out.scenepkg");
    let result = publish(
        &output,
        &mut video,
        identity(bytes),
        &spec,
        Some(&mut license),
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(result.video, identity(bytes));
    assert_eq!(result.license, Some(identity(license_bytes)));
    assert_eq!(
        result.archive_bytes,
        std::fs::metadata(&output).unwrap().len()
    );
    let mut archive = zip::ZipArchive::new(File::open(&output).unwrap()).unwrap();
    assert_eq!(archive.len(), 3);
    assert!(archive.comment().is_empty());
    for (name, expected) in [
        (manifest::MEDIA_PATH, bytes.as_slice()),
        (manifest::LICENSE_PATH, license_bytes),
        ("manifest.json", result.manifest.as_slice()),
    ] {
        let mut entry = archive.by_name(name).unwrap();
        assert_eq!(entry.compression(), CompressionMethod::Stored);
        let mut actual = Vec::new();
        entry.read_to_end(&mut actual).unwrap();
        assert_eq!(actual, expected);
    }
    let value: serde_json::Value = serde_json::from_slice(&result.manifest).unwrap();
    assert_eq!(value["files"][0]["bytes"], bytes.len());
    assert_eq!(value["files"][1]["bytes"], license_bytes.len());
    assert_eq!(std::fs::read(&license_path).unwrap(), license_bytes);
    assert_eq!(
        std::fs::read(owned.path().join("retained.mp4")).unwrap(),
        bytes
    );
}

#[test]
fn collision_cancel_and_changed_retained_bytes_preserve_sources_and_destination() {
    let owned = tempfile::tempdir().unwrap();
    let bytes = b"unchanged retained input";
    let mut video = source(owned.path(), bytes);
    let spec = example();
    let output = owned.path().join("out.scenepkg");
    std::fs::write(&output, b"existing destination").unwrap();
    let err = publish(
        &output,
        &mut video,
        identity(bytes),
        &spec,
        None,
        &AtomicBool::new(false),
    )
    .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(std::fs::read(&output).unwrap(), b"existing destination");
    let fresh = owned.path().join("fresh.scenepkg");
    assert_eq!(
        publish(
            &fresh,
            &mut video,
            identity(bytes),
            &spec,
            None,
            &AtomicBool::new(true)
        )
        .unwrap_err()
        .kind(),
        io::ErrorKind::Interrupted
    );
    let mut wrong = identity(bytes);
    wrong.sha256[0] ^= 1;
    assert!(
        publish(
            &fresh,
            &mut video,
            wrong,
            &spec,
            None,
            &AtomicBool::new(false)
        )
        .is_err()
    );
    assert!(!fresh.exists());
    assert_eq!(
        std::fs::read_dir(owned.path()).unwrap().count(),
        2,
        "no leaked staging file"
    );
    assert_eq!(
        std::fs::read(owned.path().join("retained.mp4")).unwrap(),
        bytes
    );
    publish(
        &fresh,
        &mut video,
        identity(bytes),
        &spec,
        None,
        &AtomicBool::new(false),
    )
    .unwrap();
    let first = std::fs::read(&fresh).unwrap();
    assert_eq!(
        publish(
            &fresh,
            &mut video,
            identity(bytes),
            &spec,
            None,
            &AtomicBool::new(false)
        )
        .unwrap_err()
        .kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(std::fs::read(&fresh).unwrap(), first);
}

#[test]
fn declared_license_is_never_dropped_or_replaced_by_invalid_text() {
    let owned = tempfile::tempdir().unwrap();
    let bytes = b"retained";
    let mut video = source(owned.path(), bytes);
    let mut spec = example();
    spec.rights.license_attached = true;
    let output = owned.path().join("out.scenepkg");
    assert!(
        publish(
            &output,
            &mut video,
            identity(bytes),
            &spec,
            None,
            &AtomicBool::new(false)
        )
        .is_err()
    );
    let path = owned.path().join("license.bin");
    std::fs::write(&path, [0xff, 0xfe]).unwrap();
    let mut file = File::open(&path).unwrap();
    assert!(
        publish(
            &output,
            &mut video,
            identity(bytes),
            &spec,
            Some(&mut file),
            &AtomicBool::new(false)
        )
        .is_err()
    );
    assert!(!output.exists());
    assert_eq!(std::fs::read(path).unwrap(), [0xff, 0xfe]);
}

#[test]
fn streaming_cancellation_and_size_changes_refuse_before_a_complete_archive() {
    struct CancelAfterRead<'a> {
        reader: Cursor<Vec<u8>>,
        cancel: &'a AtomicBool,
    }
    impl Read for CancelAfterRead<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let n = self.reader.read(buffer)?;
            self.cancel.store(true, Ordering::Relaxed);
            Ok(n)
        }
    }
    let bytes = vec![7; BUFFER_BYTES + 7];
    let cancelled = AtomicBool::new(false);
    let mut input = CancelAfterRead {
        reader: Cursor::new(bytes.clone()),
        cancel: &cancelled,
    };
    let mut output = Cursor::new(Vec::new());
    let err = write_archive(
        &mut output,
        &mut input,
        identity(&bytes),
        b"{}",
        None,
        &cancelled,
    )
    .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::Interrupted);
    assert!(input.reader.position() < bytes.len() as u64);
    for actual in [
        b"too short".as_slice(),
        b"expected bytes and extra".as_slice(),
    ] {
        let mut target = Cursor::new(Vec::new());
        assert!(
            write_archive(
                &mut target,
                &mut &actual[..],
                identity(b"expected bytes"),
                b"{}",
                None,
                &AtomicBool::new(false)
            )
            .is_err()
        );
    }
}
