//! Owned generated-byte storage witnesses; no helper/model or speech inference.
use super::*;

fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn read_locked(file: &mut File) -> Vec<u8> {
    use std::io::{Seek, SeekFrom};
    file.seek(SeekFrom::Start(0)).unwrap();
    let mut result = Vec::new();
    file.read_to_end(&mut result).unwrap();
    result
}

#[test]
fn verified_copy_retains_exact_bytes_after_original_is_replaced() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("generated-source");
    let copy = directory.path().join("private-snapshot");
    let bytes: Vec<u8> = (0..131_089)
        .map(|i| ((i * 17 + i / 31) % 251) as u8)
        .collect();
    std::fs::write(&source, &bytes).unwrap();
    let cancel = AtomicBool::new(false);
    let mut locked = snapshot(&source, &copy, bytes.len() as u64, digest(&bytes), &cancel).unwrap();
    assert_eq!(
        read_locked(&mut locked),
        bytes,
        "the returned handle must address the verified copy"
    );
    let changed = b"same path now has a different source";
    std::fs::write(&source, changed).unwrap();
    assert_eq!(
        read_locked(&mut locked),
        bytes,
        "later source-path mutation cannot replace owned runtime bytes"
    );
    let refused = directory.path().join("second-snapshot");
    assert_eq!(
        snapshot(
            &source,
            &refused,
            changed.len() as u64,
            digest(&bytes),
            &cancel
        )
        .unwrap_err()
        .kind,
        ErrorKind::ModelMismatch,
        "matching declared length does not waive the original hash"
    );
    drop(locked);
    assert_eq!(std::fs::read(&copy).unwrap(), bytes);
    assert_eq!(std::fs::read(&source).unwrap(), changed);
}

#[test]
fn snapshot_size_refusal_precedes_destination_creation_and_preserves_source() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("generated-source");
    let bytes = b"literal runtime bytes";
    std::fs::write(&source, bytes).unwrap();
    for declared in [bytes.len() as u64 - 1, bytes.len() as u64 + 1] {
        let destination = directory.path().join(format!("refused-{declared}"));
        let error = snapshot(
            &source,
            &destination,
            declared,
            digest(bytes),
            &AtomicBool::new(false),
        )
        .unwrap_err();
        assert_eq!(error.kind, ErrorKind::ModelMismatch);
        assert!(
            !destination.exists(),
            "size refusal must not publish any snapshot"
        );
        assert_eq!(std::fs::read(&source).unwrap(), bytes);
    }
}

#[test]
fn snapshot_same_size_wrong_hash_refuses_and_never_clobbers_existing_destination() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("generated-source");
    let destination = directory.path().join("private-snapshot");
    let bytes = b"runtime A";
    std::fs::write(&source, bytes).unwrap();
    let error = snapshot(
        &source,
        &destination,
        bytes.len() as u64,
        digest(b"runtime B"),
        &AtomicBool::new(false),
    )
    .unwrap_err();
    assert_eq!(
        error.kind,
        ErrorKind::ModelMismatch,
        "same byte count must not admit wrong contents"
    );
    // A failed low-level snapshot can leave its owned file inside the caller's
    // private TempDir; VerifiedRuntime owns that directory's teardown.
    assert_eq!(std::fs::read(&destination).unwrap(), bytes);
    let protected = b"preexisting destination must stay byte-identical";
    std::fs::write(&destination, protected).unwrap();
    assert_eq!(
        snapshot(
            &source,
            &destination,
            bytes.len() as u64,
            digest(bytes),
            &AtomicBool::new(false)
        )
        .unwrap_err()
        .kind,
        ErrorKind::Io
    );
    assert_eq!(std::fs::read(&destination).unwrap(), protected);
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
}

#[test]
fn cancellation_precedes_source_open_or_destination_creation() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("deliberately-missing-source");
    let destination = directory.path().join("must-not-exist");
    assert_eq!(
        snapshot(
            &source,
            &destination,
            1,
            digest(b"x"),
            &AtomicBool::new(true)
        )
        .unwrap_err()
        .kind,
        ErrorKind::Cancelled,
        "cancelled ownership must not turn into an unrelated missing-file error"
    );
    assert!(!source.exists());
    assert!(!destination.exists());
}

#[test]
fn runtime_selection_checks_regular_absolute_paths_without_claiming_hash_readiness() {
    let directory = tempfile::tempdir().unwrap();
    let model = directory.path().join("fake-model");
    let vad = directory.path().join("fake-vad");
    std::fs::write(&model, b"not a real model").unwrap();
    std::fs::write(&vad, b"not a real VAD").unwrap();
    let config = RuntimeConfig::installed(model.clone(), vad.clone()).unwrap();
    assert_eq!(config.model_path(), model.canonicalize().unwrap());
    assert_eq!(config.vad_path(), vad.canonicalize().unwrap());
    assert_eq!(
        RuntimeConfig::installed(PathBuf::from("relative-model"), vad.clone())
            .unwrap_err()
            .kind,
        ErrorKind::Unavailable
    );
    assert_eq!(
        RuntimeConfig::installed(directory.path().to_owned(), vad.clone())
            .unwrap_err()
            .kind,
        ErrorKind::Unavailable
    );
    assert_eq!(
        RuntimeConfig::installed(model, directory.path().join("absent"))
            .unwrap_err()
            .kind,
        ErrorKind::Unavailable
    );
}

#[test]
fn private_runtime_close_removes_only_its_directory_after_releasing_locks() {
    let parent = tempfile::tempdir().unwrap();
    let directory = tempfile::tempdir_in(parent.path()).unwrap();
    let owned_path = directory.path().to_owned();
    let unrelated = parent.path().join("foreign-control");
    let original = parent.path().join("source-control");
    std::fs::write(&unrelated, b"preserve sibling").unwrap();
    std::fs::write(&original, b"original runtime").unwrap();
    let destination = owned_path.join("model.bin");
    let file = snapshot(
        &original,
        &destination,
        16,
        digest(b"original runtime"),
        &AtomicBool::new(false),
    )
    .unwrap();
    let runtime = VerifiedRuntime {
        helper: owned_path.join("helper"),
        model: destination,
        vad: owned_path.join("vad"),
        nonce: [0; 16],
        directory_path: owned_path.clone(),
        _files: vec![file],
        _directory: directory,
    };
    runtime.close().unwrap();
    assert!(!owned_path.exists());
    assert_eq!(std::fs::read(unrelated).unwrap(), b"preserve sibling");
    assert_eq!(std::fs::read(original).unwrap(), b"original runtime");
}

#[cfg(windows)]
#[test]
fn locked_snapshot_rejects_write_and_delete_until_its_owned_handle_is_dropped() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("source");
    let destination = directory.path().join("snapshot");
    let bytes = b"immutable during the child request";
    std::fs::write(&source, bytes).unwrap();
    let mut locked = snapshot(
        &source,
        &destination,
        bytes.len() as u64,
        digest(bytes),
        &AtomicBool::new(false),
    )
    .unwrap();
    assert!(
        OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&destination)
            .is_err(),
        "Windows snapshot must exclude a writer"
    );
    assert!(
        std::fs::remove_file(&destination).is_err(),
        "Windows snapshot must exclude deletion"
    );
    assert_eq!(read_locked(&mut locked), bytes);
    drop(locked);
    std::fs::write(&destination, b"allowed only after retirement").unwrap();
    std::fs::remove_file(&destination).unwrap();
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
}

struct CountedDiagnostics {
    remaining: usize,
    consumed: Arc<std::sync::atomic::AtomicUsize>,
}
impl Read for CountedDiagnostics {
    fn read(&mut self, destination: &mut [u8]) -> io::Result<usize> {
        let count = self.remaining.min(destination.len());
        destination[..count].fill(b'x');
        self.remaining -= count;
        self.consumed.fetch_add(count, Ordering::SeqCst);
        Ok(count)
    }
}

#[test]
fn diagnostics_drain_accepts_exact_limit_and_stops_reading_after_first_overshoot() {
    let exact = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    drain_stderr(CountedDiagnostics {
        remaining: STDERR_CAP,
        consumed: Arc::clone(&exact),
    })
    .unwrap();
    assert_eq!(exact.load(Ordering::SeqCst), STDERR_CAP);
    let overflow = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    assert_eq!(
        drain_stderr(CountedDiagnostics {
            remaining: STDERR_CAP + 1,
            consumed: Arc::clone(&overflow)
        })
        .unwrap_err()
        .kind,
        ErrorKind::Protocol
    );
    assert_eq!(overflow.load(Ordering::SeqCst), STDERR_CAP + 1);
    let long = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    assert_eq!(
        drain_stderr(CountedDiagnostics {
            remaining: STDERR_CAP * 10,
            consumed: Arc::clone(&long)
        })
        .unwrap_err()
        .kind,
        ErrorKind::Protocol
    );
    assert_eq!(
        long.load(Ordering::SeqCst),
        STDERR_CAP + 4096,
        "diagnostics are abandoned after one bounded read overshoots"
    );
}
