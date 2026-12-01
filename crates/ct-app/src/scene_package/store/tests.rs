//! Generated literal payloads test storage, not native codecs or render clocks.
use super::*;
use crate::scene_package::manifest::{AudioStream, FrameRate};
use std::io::Write;

fn metadata() -> RecordingMetadata {
    RecordingMetadata {
        width: 32,
        height: 16,
        duration: 23_520_000,
        frame_rate: FrameRate { num: 30, den: 1 },
        audio_streams: vec![AudioStream {
            sample_rate: 48_000,
            channels: 2,
            language: Some("en".into()),
        }],
    }
}

fn fixture() -> (tempfile::TempDir, Store, PathBuf) {
    let parent = tempfile::tempdir().unwrap();
    let directory = parent.path().join("store");
    fs::create_dir(&directory).unwrap();
    let store = Store::initialize(&directory).unwrap();
    let source = parent.path().join("generated.mp4");
    fs::write(&source, b"literal rendered fixture bytes").unwrap();
    (parent, store, source)
}

#[test]
fn reopen_reuses_exact_payload_and_receipt_with_output_clock_metadata() {
    let (_parent, store, source) = fixture();
    let key = [7; 32];
    let cancel = AtomicBool::new(false);
    let mut artifact = store.publish(&key, &source, metadata(), &cancel).unwrap();
    assert_eq!(artifact.metadata(), &metadata());
    assert_eq!(artifact.bytes(), fs::metadata(&source).unwrap().len());
    let mut payload = Vec::new();
    artifact.file_mut().read_to_end(&mut payload).unwrap();
    assert_eq!(payload, fs::read(&source).unwrap());
    let paths = store.paths(&key);
    let receipt = fs::read(&paths[1]).unwrap();
    assert_eq!(receipt, fs::read(&paths[2]).unwrap());
    let root = store.root.path.clone();
    drop((artifact, store));
    let reopened = Store::open(&root).unwrap();
    let reused = reopened.lookup(&key, &cancel).unwrap().unwrap();
    assert_eq!(reused.path(), paths[0]);
    assert_eq!(reused.metadata(), &metadata());
    drop(reused);
    let repeated = reopened
        .publish(&key, &source, metadata(), &cancel)
        .unwrap();
    assert_eq!(repeated.path(), paths[0]);
    assert_eq!(fs::read(&paths[1]).unwrap(), receipt);
    assert_eq!(fs::read_dir(root).unwrap().count(), 4);
}

#[test]
fn known_missing_partial_or_changed_artifact_is_never_silently_replaced() {
    for mode in 0..7 {
        let (_parent, store, source) = fixture();
        let key = [9; 32];
        let cancel = AtomicBool::new(false);
        drop(store.publish(&key, &source, metadata(), &cancel).unwrap());
        let paths = store.paths(&key);
        match mode {
            0 => fs::remove_file(&paths[0]).unwrap(),
            1 => fs::remove_file(&paths[1]).unwrap(),
            2 => fs::remove_file(&paths[2]).unwrap(),
            3 => {
                fs::remove_file(&paths[0]).unwrap();
                fs::remove_file(&paths[1]).unwrap();
            }
            4 => {
                let size = fs::metadata(&paths[0]).unwrap().len() as usize;
                fs::write(&paths[0], vec![b'x'; size]).unwrap();
            }
            5 => fs::write(&paths[1], b"{}").unwrap(),
            _ => {
                let bytes = fs::read(&paths[0]).unwrap();
                fs::rename(
                    &paths[0],
                    source.with_file_name("retained-old-identity.mp4"),
                )
                .unwrap();
                fs::write(&paths[0], bytes).unwrap();
            }
        }
        let before = paths.each_ref().map(|path| fs::read(path).ok());
        let reopened = Store::open(&store.root.path).unwrap();
        assert!(reopened.lookup(&key, &cancel).is_err(), "mode {mode}");
        assert!(
            reopened
                .publish(&key, &source, metadata(), &cancel)
                .is_err(),
            "mode {mode}"
        );
        assert_eq!(paths.each_ref().map(|path| fs::read(path).ok()), before);
    }
}

#[test]
fn equal_fingerprint_with_different_bytes_or_metadata_refuses_without_clobber() {
    let (_parent, store, source) = fixture();
    let key = [11; 32];
    let cancel = AtomicBool::new(false);
    drop(store.publish(&key, &source, metadata(), &cancel).unwrap());
    let paths = store.paths(&key);
    let original = paths.each_ref().map(|path| fs::read(path).unwrap());
    let mut changed = metadata();
    changed.duration += 1;
    assert!(store.publish(&key, &source, changed, &cancel).is_err());
    fs::write(&source, b"a different native render").unwrap();
    assert!(store.publish(&key, &source, metadata(), &cancel).is_err());
    assert_eq!(
        paths.each_ref().map(|path| fs::read(path).unwrap()),
        original
    );
}

#[test]
fn initialization_is_explicit_and_never_erases_foreign_or_partial_files() {
    let parent = tempfile::tempdir().unwrap();
    assert!(Store::open(parent.path()).is_err());
    assert_eq!(fs::read_dir(parent.path()).unwrap().count(), 0);
    let user = parent.path().join("user.txt");
    fs::write(&user, b"not a store").unwrap();
    assert!(Store::initialize(parent.path()).is_err());
    assert_eq!(fs::read(&user).unwrap(), b"not a store");
    let (_parent, store, source) = fixture();
    let unknown = store.root.path.join(".ct-render-foreign");
    fs::write(&unknown, b"must survive").unwrap();
    let key = [15; 32];
    let payload = store.paths(&key)[0].clone();
    fs::write(&payload, b"uncommitted output").unwrap();
    assert!(store.lookup(&key, &AtomicBool::new(false)).is_err());
    assert!(
        store
            .publish(&key, &source, metadata(), &AtomicBool::new(false))
            .is_err()
    );
    assert_eq!(fs::read(payload).unwrap(), b"uncommitted output");
    assert_eq!(fs::read(unknown).unwrap(), b"must survive");
}

#[test]
fn cancellation_cleans_only_owned_partial_copy_and_never_publishes_it() {
    struct Cancelling<'a> {
        file: &'a mut File,
        cancel: &'a AtomicBool,
    }
    impl Write for Cancelling<'_> {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let count = self.file.write(bytes)?;
            self.cancel.store(true, Ordering::Release);
            Ok(count)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.file.flush()
        }
    }
    let (_parent, store, source) = fixture();
    let key = [17; 32];
    let cancel = AtomicBool::new(true);
    assert_eq!(
        store
            .publish(&key, &source, metadata(), &cancel)
            .err()
            .unwrap()
            .kind(),
        io::ErrorKind::Interrupted
    );
    cancel.store(false, Ordering::Release);
    let unknown = store.root.path.join(".ct-render-foreign");
    fs::write(&unknown, b"not our partial").unwrap();
    let mut input = File::open(&source).unwrap();
    let mut temporary = OwnedTemp::new(&store.root.path).unwrap();
    let error = receipt::copy_and_digest(
        &mut input,
        &mut Cancelling {
            file: temporary.file_mut(),
            cancel: &cancel,
        },
        fs::metadata(&source).unwrap().len(),
        &cancel,
    )
    .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    drop(temporary);
    assert_eq!(fs::read_dir(&store.root.path).unwrap().count(), 2);
    assert_eq!(fs::read(unknown).unwrap(), b"not our partial");
    cancel.store(false, Ordering::Release);
    assert!(store.lookup(&key, &cancel).unwrap().is_none());
    assert!(store.publish(&key, &source, metadata(), &cancel).is_ok());
}

#[test]
fn concurrent_equal_publishers_reuse_or_refuse_without_overwriting_the_winner() {
    let (_parent, store, source) = fixture();
    let key = [21; 32];
    let barrier = Arc::new(std::sync::Barrier::new(2));
    let results = std::thread::scope(|scope| {
        let jobs: Vec<_> = (0..2)
            .map(|_| {
                let store = store.clone();
                let source = source.clone();
                let barrier = Arc::clone(&barrier);
                scope.spawn(move || {
                    barrier.wait();
                    store.publish(&key, &source, metadata(), &AtomicBool::new(false))
                })
            })
            .collect();
        jobs.into_iter()
            .map(|job| job.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert!(results.iter().any(Result::is_ok));
    drop(results);
    let artifact = store
        .lookup(&key, &AtomicBool::new(false))
        .unwrap()
        .unwrap();
    assert_eq!(artifact.metadata(), &metadata());
    assert_eq!(
        fs::read(artifact.path()).unwrap(),
        fs::read(source).unwrap()
    );
    assert_eq!(fs::read_dir(&store.root.path).unwrap().count(), 4);
}
