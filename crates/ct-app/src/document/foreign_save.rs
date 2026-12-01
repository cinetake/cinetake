//! Generated saves must cooperate with another editor's checkpoint ownership.
use super::*;
use std::fs;

fn edit(doc: &mut Document, value: u8) {
    doc.editor
        .apply("Generated edit", |p| {
            p.settings.background[0] = value;
            Ok::<_, ()>(())
        })
        .unwrap();
}

#[test]
fn another_documents_active_checkpoint_cannot_be_saved_over_then_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let mut owner = Document::new(Project::default(), None);
    edit(&mut owner, 41);
    owner.checkpoint_recovery_in(dir.path()).unwrap();
    let path = owner.autosave_file.clone();
    let bytes = fs::read(&path).unwrap();
    let mut saver = Document::new(Project::default(), None);
    edit(&mut saver, 83);
    let revision = saver.editor.revision();
    let undo = saver.editor.undo_id();
    let result = saver.save_as(&path);
    if result.is_ok() {
        owner.discard_autosave();
        assert!(
            path.exists(),
            "a successful foreign Save As was deleted by the checkpoint owner"
        );
    }
    assert!(
        result.is_err(),
        "active checkpoint must reject a foreign save"
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(saver.path, None);
    assert!(saver.is_dirty());
    assert_eq!(saver.editor.revision(), revision);
    assert_eq!(saver.editor.undo_id(), undo);
    assert_eq!(owner.root_project().settings.background[0], 41);
    owner.discard_autosave();
    assert!(!path.exists());
    assert!(saver.editor.undo());
    assert_eq!(saver.root_project(), &Project::default());
    assert!(saver.editor.redo());
    assert_eq!(saver.root_project().settings.background[0], 83);
}

#[test]
fn a_released_checkpoint_saved_by_another_document_becomes_an_ordinary_project() {
    let dir = tempfile::tempdir().unwrap();
    let mut owner = Document::new(Project::default(), None);
    owner.checkpoint_recovery_in(dir.path()).unwrap();
    let path = owner.autosave_file.clone();
    drop(owner);
    let mut saver = Document::new(Project::default(), None);
    edit(&mut saver, 73);
    saver.save_as(&path).unwrap();
    assert_eq!(Project::load(&path).unwrap(), *saver.root_project());
    assert!(!saver.is_dirty());
    assert!(
        Document::from_recovery(&path).is_err(),
        "explicitly saved project must not become a disposable recovery copy"
    );
    let mut reopened = Document::open(&path).unwrap();
    edit(&mut reopened, 92);
    reopened.save_as(&path).unwrap();
    assert_eq!(Project::load(&path).unwrap(), *reopened.root_project());
    assert!(Document::from_recovery(&path).is_err());
    reopened.discard_autosave();
    saver.discard_autosave();
    assert!(path.exists());
}

#[test]
fn ordinary_overwrite_outside_a_checkpoint_directory_keeps_existing_behavior() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ordinary.ctproj");
    Project::default().save(&path).unwrap();
    let mut saver = Document::open(&path).unwrap();
    edit(&mut saver, 64);
    saver.save_as(&path).unwrap();
    assert_eq!(Project::load(&path).unwrap(), *saver.root_project());
    assert!(!saver.is_dirty());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    assert!(saver.editor.undo());
    assert!(saver.is_dirty());
    assert!(saver.editor.redo());
    assert!(!saver.is_dirty());
}

#[test]
fn opened_checkpoint_and_parent_alias_cannot_bypass_another_live_owner() {
    let dir = tempfile::tempdir().unwrap();
    let mut owner = Document::new(Project::default(), None);
    edit(&mut owner, 35);
    owner.checkpoint_recovery_in(dir.path()).unwrap();
    let path = owner.autosave_file.clone();
    let mut saver = Document::open(&path).unwrap();
    edit(&mut saver, 86);
    let alias = dir.path().join(".").join(path.file_name().unwrap());
    assert!(same_file::is_same_file(&alias, &path).unwrap());
    assert!(saver.save_as(&alias).is_err());
    assert_eq!(saver.path.as_ref(), Some(&path));
    assert!(saver.is_dirty());
    assert_eq!(Project::load(&path).unwrap(), *owner.root_project());
    edit(&mut owner, 37);
    owner.last_autosave -= AUTOSAVE_INTERVAL;
    owner.autosave_if_due();
    assert_eq!(Project::load(&path).unwrap(), *owner.root_project());
    // Atomic replacement of a distinct hardlink name leaves the checkpoint intact.
    let hardlink = dir.path().join("independent.ctproj");
    fs::hard_link(&path, &hardlink).unwrap();
    saver.save_as(&hardlink).unwrap();
    owner.discard_autosave();
    assert!(!path.exists());
    assert_eq!(Project::load(&hardlink).unwrap(), *saver.root_project());
    assert!(!saver.is_dirty());
}

#[test]
fn busy_directory_gate_rejects_without_losing_savers_own_checkpoint() {
    let dir = tempfile::tempdir().unwrap();
    let mut saver = Document::new(Project::default(), None);
    edit(&mut saver, 66);
    saver.checkpoint_recovery_in(dir.path()).unwrap();
    let checkpoint = saver.autosave_file.clone();
    let bytes = fs::read(&checkpoint).unwrap();
    let destination = dir.path().join("new-project.ctproj");
    let gate = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(dir.path().join(".ct-autosave-owners/gate"))
        .unwrap();
    gate.try_lock().unwrap();
    let undo = saver.editor.undo_id();
    assert!(saver.save_as(&destination).is_err());
    assert!(!destination.exists());
    assert_eq!(fs::read(&checkpoint).unwrap(), bytes);
    assert!(saver.has_autosave && saver.is_dirty());
    assert_eq!(saver.path, None);
    assert_eq!(saver.editor.undo_id(), undo);
    drop(gate);
    saver.save_as(&destination).unwrap();
    assert!(!checkpoint.exists());
    assert_eq!(Project::load(&destination).unwrap(), *saver.root_project());
    assert!(!saver.is_dirty());
    assert!(Document::from_recovery(&destination).is_err());
}

#[test]
fn failed_foreign_promotion_preserves_bytes_history_and_can_retry() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("blocked.ctproj");
    fs::create_dir(&path).unwrap();
    let protected = path.join("unrelated");
    fs::write(&protected, b"keep").unwrap();
    let mut saver = Document::new(Project::default(), None);
    edit(&mut saver, 44);
    saver.checkpoint_recovery_in(dir.path()).unwrap();
    let checkpoint = saver.autosave_file.clone();
    let bytes = fs::read(&checkpoint).unwrap();
    let undo = saver.editor.undo_id();
    assert!(saver.save_as(&path).is_err());
    assert_eq!(fs::read(&protected).unwrap(), b"keep");
    assert_eq!(fs::read(&checkpoint).unwrap(), bytes);
    assert!(saver.is_dirty() && saver.has_autosave);
    assert_eq!(saver.path, None);
    assert_eq!(saver.editor.undo_id(), undo);
    fs::remove_file(&protected).unwrap();
    fs::remove_dir(&path).unwrap();
    saver.save_as(&path).unwrap();
    assert!(!checkpoint.exists());
    assert_eq!(Project::load(&path).unwrap(), *saver.root_project());
    assert!(Document::from_recovery(&path).is_err());
}

#[test]
fn foreign_save_recovers_pending_intent_but_rejects_unknown_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("checkpoint.ctproj");
    Project::default().save(&path).unwrap();
    let owner = lease::Lease::acquire(&path).unwrap();
    let slot = dir.path().join(".ct-autosave-owners/checkpoint.ctproj");
    let marker = slot.join("promotion");
    let stage = slot.join(".ct-promote-generated123");
    fs::write(&stage, b"unpublished generated data").unwrap();
    fs::write(&marker, ".ct-promote-generated123").unwrap();
    drop(owner);
    let mut saver = Document::new(Project::default(), None);
    edit(&mut saver, 87);
    saver.save_as(&path).unwrap();
    assert!(!stage.exists());
    assert_eq!(Project::load(&path).unwrap(), *saver.root_project());
    let saved = fs::read(&path).unwrap();
    fs::write(&marker, "unrelated-file").unwrap();
    fs::write(slot.join("unrelated-file"), b"keep").unwrap();
    edit(&mut saver, 39);
    let undo = saver.editor.undo_id();
    assert!(saver.save_as(&path).is_err());
    assert_eq!(fs::read(&path).unwrap(), saved);
    assert_eq!(fs::read(&marker).unwrap(), b"unrelated-file");
    assert_eq!(fs::read(slot.join("unrelated-file")).unwrap(), b"keep");
    assert!(saver.is_dirty());
    assert_eq!(saver.editor.undo_id(), undo);
}

#[cfg(windows)]
#[test]
fn filesystem_case_alias_keeps_foreign_active_checkpoint_protected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("CaseCheckpoint.ctproj");
    let alias = dir.path().join("cASEcHECKPOINT.CTPROJ");
    Project::default().save(&path).unwrap();
    let owner = Document::from_recovery(&path).unwrap();
    if !alias.exists() {
        // Windows also permits explicitly case-sensitive directories.
        return;
    }
    assert!(same_file::is_same_file(&path, &alias).unwrap());
    let original = fs::read(&path).unwrap();
    let mut saver = Document::new(Project::default(), None);
    edit(&mut saver, 91);
    assert!(saver.save_as(&alias).is_err());
    assert_eq!(fs::read(&path).unwrap(), original);
    assert!(saver.is_dirty());
    drop(owner);
}
