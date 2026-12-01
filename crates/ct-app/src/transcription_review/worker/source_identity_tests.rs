use super::*;
use std::io::Cursor;

#[test]
fn original_file_digest_is_literal_and_pin_rechecks_requested_path() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("original-source");
    let other = directory.path().join("same-bytes-different-file");
    std::fs::write(&path, b"abc").unwrap();
    std::fs::write(&other, b"abc").unwrap();
    let cancel = AtomicBool::new(false);
    let pin = SourcePin::open(&path, &cancel).unwrap();
    assert_eq!(pin.fingerprint().bytes, 3);
    assert_eq!(
        pin.fingerprint().sha256,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert!(pin.verify(&path, &cancel).is_ok());
    assert!(pin.verify(&other, &cancel).is_err());
    let snapshot = pin.snapshot().clone();
    #[cfg(windows)]
    {
        assert!(OpenOptions::new().write(true).open(&path).is_err());
        assert!(std::fs::remove_file(&path).is_err());
        assert!(std::fs::rename(&path, directory.path().join("moved")).is_err());
        assert!(pin.verify(&path, &cancel).is_ok());
    }
    #[cfg(not(windows))]
    {
        std::fs::write(&path, b"different-size").unwrap();
        assert!(pin.verify(&path, &cancel).is_err());
    }
    drop(pin);
    std::fs::write(&path, b"different-size").unwrap();
    assert!(!snapshot.matches(&path));
    let replacement = SourcePin::open(&path, &cancel).unwrap();
    assert_ne!(replacement.fingerprint().bytes, 3);
    drop(replacement);
    std::fs::remove_file(&path).unwrap();
    assert!(SourcePin::open(&path, &cancel).is_err());
}

#[test]
fn hashing_polls_between_bounded_reads_and_refuses_wrong_length_or_cancel() {
    struct CancellingRead<'a> {
        cancel: &'a AtomicBool,
        calls: usize,
    }
    impl Read for CancellingRead<'_> {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            self.calls += 1;
            assert_eq!(out.len(), 65_536);
            out.fill(b'a');
            self.cancel.store(true, Ordering::Release);
            Ok(out.len())
        }
    }
    let cancel = AtomicBool::new(false);
    let mut reader = CancellingRead {
        cancel: &cancel,
        calls: 0,
    };
    assert_eq!(
        hash_original(&mut reader, 131_072, &cancel).unwrap_err(),
        "cancelled"
    );
    assert_eq!(
        reader.calls, 1,
        "must not issue a second read after cancellation"
    );
    let directory = tempfile::tempdir().unwrap();
    let absent = directory.path().join("absent");
    assert_eq!(SourcePin::open(&absent, &cancel).unwrap_err(), "cancelled");
    cancel.store(false, Ordering::Release);
    for expected in [2, 4] {
        assert_eq!(
            hash_original(&mut Cursor::new(b"abc"), expected, &cancel).unwrap_err(),
            "source changed"
        );
    }
    assert_eq!(
        hash_original(&mut Cursor::new(b"abc"), 3, &cancel)
            .unwrap()
            .sha256,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}
