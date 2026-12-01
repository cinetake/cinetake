#![cfg(windows)]
// Admission pins the archive, which exists on Windows only.

use super::super::{fixtures, read};
use super::{PACKAGE, Progress, stage};
use sha2::{Digest, Sha256};
use std::sync::{Mutex, atomic::AtomicBool};

fn admitted() -> super::Admitted {
    read(
        &fixtures::path("examples/packages/project-cut.scenepkg"),
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap_or_else(|report| panic!("{report:#?}"))
}

/// Spec 13.1 step 3: a new private directory, every listed file with the admitted
/// size and digest, held against change, and removed again without a trace.
#[test]
fn staging_writes_the_admitted_bytes_into_a_new_directory_and_holds_them() {
    let admitted = admitted();
    let parent = tempfile::tempdir().unwrap();
    std::fs::write(parent.path().join("foreign.txt"), b"not ours").unwrap();
    let seen = Mutex::new(Vec::new());
    let staged = stage(
        &admitted,
        parent.path(),
        &AtomicBool::new(false),
        |progress| seen.lock().unwrap().push(progress),
    )
    .unwrap_or_else(|failure| panic!("{failure:#?}"));

    assert_eq!(staged.root().parent(), Some(parent.path()));
    assert_eq!(staged.package(), staged.root().join(PACKAGE));
    for listed in &admitted.manifest.files {
        let file = staged
            .file(&listed.path)
            .expect("every listed file is staged");
        let bytes = std::fs::read(file).unwrap();
        assert_eq!(bytes.len() as u64, listed.bytes, "{}", listed.path);
        assert_eq!(Sha256::digest(&bytes)[..], listed.sha256, "{}", listed.path);
        // Readable by anyone who may, writable and removable by nobody else.
        assert!(std::fs::OpenOptions::new().write(true).open(file).is_err());
        assert!(std::fs::remove_file(file).is_err());
    }
    assert_eq!(
        std::fs::read_dir(staged.package().join("media"))
            .unwrap()
            .count(),
        7
    );
    let seen = seen.into_inner().unwrap();
    let total: u64 = admitted.manifest.files.iter().map(|file| file.bytes).sum();
    assert_eq!(
        seen.last(),
        Some(&Progress {
            files_done: 7,
            files_total: 7,
            bytes_done: total,
            bytes_total: total
        })
    );
    assert!(
        seen.windows(2)
            .all(|pair| pair[0].bytes_done <= pair[1].bytes_done)
    );

    let root = staged.root().to_owned();
    assert!(staged.remove().is_empty());
    assert!(!root.exists());
    // Only what this run created is gone.
    assert_eq!(
        std::fs::read(parent.path().join("foreign.txt")).unwrap(),
        b"not ours"
    );
}

#[test]
fn staging_that_fails_removes_what_it_created_and_nothing_else() {
    let admitted = admitted();
    let parent = tempfile::tempdir().unwrap();
    std::fs::write(parent.path().join("foreign.txt"), b"not ours").unwrap();
    // Cancelled after the third file began.
    let cancel = AtomicBool::new(false);
    let failure = stage(&admitted, parent.path(), &cancel, |progress| {
        if progress.files_done == 2 {
            cancel.store(true, std::sync::atomic::Ordering::Release);
        }
    })
    .unwrap_err();
    assert_eq!(failure.report.issues[0].code, "CANCELLED");
    assert!(failure.left_behind.is_empty(), "{:?}", failure.left_behind);
    let left: Vec<_> = std::fs::read_dir(parent.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(left, ["foreign.txt"]);

    // A parent that does not exist is an error, and nothing is created for it.
    let missing = parent.path().join("missing");
    let failure = stage(&admitted, &missing, &AtomicBool::new(false), |_| {}).unwrap_err();
    assert_eq!(failure.report.issues[0].code, "IO-010");
    assert!(!missing.exists());
}

/// What could not be removed is reported and stays: here a file another program
/// put into the staging directory, which is not this run's to delete.
#[test]
fn staging_reports_what_it_could_not_remove_and_leaves_foreign_data() {
    let admitted = admitted();
    let parent = tempfile::tempdir().unwrap();
    let staged = stage(&admitted, parent.path(), &AtomicBool::new(false), |_| {}).unwrap();
    let root = staged.root().to_owned();
    let foreign = staged.package().join("media").join("foreign.bin");
    std::fs::write(&foreign, b"not ours").unwrap();
    let left = staged.remove();
    assert_eq!(
        left,
        [
            root.join(PACKAGE).join("media"),
            root.join(PACKAGE),
            root.clone()
        ]
    );
    assert_eq!(std::fs::read(&foreign).unwrap(), b"not ours");
    assert_eq!(
        std::fs::read_dir(root.join(PACKAGE).join("media"))
            .unwrap()
            .count(),
        1
    );
}
