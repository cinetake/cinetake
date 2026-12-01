//! Recovery copies must follow a return to the saved history state.
//!
//! All files belong to private fixtures;
//! no recording, media decoder, device enumeration, or user settings are involved.

use super::*;

fn change(document: &mut Document, value: u8) {
    document
        .editor
        .apply("Change background", |project| {
            project.settings.background[0] = value;
            Ok::<_, ()>(())
        })
        .unwrap();
}

#[test]
fn returning_to_the_saved_state_discards_only_this_documents_stale_checkpoint() {
    let directory = tempfile::tempdir().unwrap();
    let project_file = directory.path().join("saved.ctake");
    let checkpoint_dir = directory.path().join("recovery");
    let mut document = Document::new(Project::default(), None);
    // Redirect the document's already unique autosave basename into owned storage
    // before any save/checkpoint can touch its normal app-data location.
    document.autosave_file = checkpoint_dir.join("owned-autosave.ctake");
    document.save_as(&project_file).unwrap();
    let saved_project = document.root_project().clone();
    let saved_bytes = std::fs::read(&project_file).unwrap();
    change(&mut document, 17);
    document.checkpoint_recovery_in(&checkpoint_dir).unwrap();
    let checkpoint = document.autosave_file.clone();
    assert!(checkpoint.is_file());
    assert_eq!(
        Project::load(&checkpoint).unwrap().settings.background[0],
        17
    );
    let unrelated = checkpoint_dir.join("other-document.ctake");
    std::fs::write(&unrelated, b"Unrelated recovery data").unwrap();

    assert!(document.editor.undo());
    assert_eq!(document.root_project(), &saved_project);
    assert!(!document.is_dirty(), "the actual saved state was restored");
    document.autosave_if_due();

    assert!(
        !checkpoint.exists(),
        "a crash must not offer the discarded dirty state"
    );
    assert_eq!(document.root_project(), &saved_project);
    assert_eq!(std::fs::read(&project_file).unwrap(), saved_bytes);
    assert_eq!(
        std::fs::read(&unrelated).unwrap(),
        b"Unrelated recovery data"
    );
    drop(document);
    directory.close().unwrap();
}

#[test]
fn cancelling_after_saving_an_intermediate_gesture_keeps_its_dirty_recovery_copy() {
    let directory = tempfile::tempdir().unwrap();
    let project_file = directory.path().join("saved.ctake");
    let checkpoint_dir = directory.path().join("recovery");
    let mut document = Document::new(Project::default(), None);
    document.autosave_file = checkpoint_dir.join("owned-autosave.ctake");
    let original = document.root_project().clone();
    let gesture = document.editor.begin_gesture("Live background");
    document
        .editor
        .apply_untracked(|project| project.settings.background[0] = 31);
    document.save_as(&project_file).unwrap();
    let saved_bytes = std::fs::read(&project_file).unwrap();
    document.editor.cancel_gesture(gesture);
    assert_eq!(document.root_project(), &original);
    assert!(
        document.is_dirty(),
        "the file contains the intermediate value"
    );
    document.checkpoint_recovery_in(&checkpoint_dir).unwrap();
    let checkpoint = document.autosave_file.clone();
    let recovery_bytes = std::fs::read(&checkpoint).unwrap();
    assert_eq!(
        Project::load(&checkpoint).unwrap().settings.background[0],
        0
    );

    document.autosave_if_due();

    assert_eq!(std::fs::read(&checkpoint).unwrap(), recovery_bytes);
    assert_eq!(std::fs::read(&project_file).unwrap(), saved_bytes);
    assert_eq!(document.root_project(), &original);
    assert!(document.is_dirty());
    drop(document);
    directory.close().unwrap();
}

fn clean_with_checkpoint() -> (tempfile::TempDir, Document, PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let mut document = Document::new(Project::default(), None);
    document.autosave_file = directory.path().join("owned.ctproj");
    change(&mut document, 23);
    document.checkpoint_recovery_in(directory.path()).unwrap();
    let checkpoint = document.autosave_file.clone();
    assert!(document.editor.undo());
    assert!(!document.is_dirty());
    assert!(document.has_autosave);
    (directory, document, checkpoint)
}

#[cfg(windows)]
#[test]
fn denied_cleanup_retains_ownership_and_retries_only_after_its_deadline() {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};

    let (directory, mut document, checkpoint) = clean_with_checkpoint();
    let before = document.root_project().clone();
    let bytes = std::fs::read(&checkpoint).unwrap();
    // A real Windows handle allows reads/writes but denies DELETE sharing.
    // No permissions outside this fixture are changed.
    let blocker = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(&checkpoint)
        .unwrap();
    document.autosave_if_due();
    assert!(document.has_autosave);
    assert_eq!(std::fs::read(&checkpoint).unwrap(), bytes);
    let retry = document
        .cleanup_retry
        .expect("failed cleanup schedules a retry");
    assert!(retry > Instant::now());
    drop(blocker);

    // The OS would permit removal now. A new attempt on every synthetic UI frame
    // would therefore delete the file, exposing an ineffective retry throttle.
    for _ in 0..100 {
        document.autosave_if_due();
    }
    assert!(checkpoint.is_file());
    assert_eq!(document.cleanup_retry, Some(retry));
    assert!(document.has_autosave);
    document.cleanup_retry = Some(Instant::now() - Duration::from_secs(1));
    document.autosave_if_due();
    assert!(!checkpoint.exists());
    assert!(!document.has_autosave);
    assert!(document.cleanup_retry.is_none());
    assert_eq!(document.root_project(), &before);
    drop(document);
    directory.close().unwrap();
}

#[test]
fn successful_or_already_missing_cleanup_does_not_touch_a_later_file_at_that_path() {
    for already_missing in [false, true] {
        let (directory, mut document, checkpoint) = clean_with_checkpoint();
        if already_missing {
            std::fs::remove_file(&checkpoint).unwrap();
        }
        document.autosave_if_due();
        assert!(!checkpoint.exists());
        assert!(!document.has_autosave);
        assert!(document.cleanup_retry.is_none());
        std::fs::write(&checkpoint, b"A later file with different ownership").unwrap();
        for _ in 0..100 {
            document.autosave_if_due();
        }
        document.discard_autosave();
        assert_eq!(
            std::fs::read(&checkpoint).unwrap(),
            b"A later file with different ownership"
        );
        drop(document);
        directory.close().unwrap();
    }
}

#[test]
fn moving_the_checkpoint_keeps_ownership_of_the_new_copy_for_clean_undo() {
    let directory = tempfile::tempdir().unwrap();
    let old_directory = directory.path().join("old");
    let new_directory = directory.path().join("new");
    let mut document = Document::new(Project::default(), None);
    document.autosave_file = old_directory.join("owned.ctproj");
    let before = document.root_project().clone();
    change(&mut document, 41);
    document.checkpoint_recovery_in(&old_directory).unwrap();
    let old_checkpoint = document.autosave_file.clone();
    document.checkpoint_recovery_in(&new_directory).unwrap();
    let new_checkpoint = document.autosave_file.clone();
    assert!(!old_checkpoint.exists());
    assert_eq!(new_checkpoint.parent(), Some(new_directory.as_path()));
    assert!(new_checkpoint.is_file());
    assert!(document.has_autosave);

    assert!(document.editor.undo());
    assert!(!document.is_dirty());
    document.autosave_if_due();
    assert!(!new_checkpoint.exists());
    assert!(!document.has_autosave);
    assert_eq!(document.root_project(), &before);
    drop(document);
    directory.close().unwrap();
}
