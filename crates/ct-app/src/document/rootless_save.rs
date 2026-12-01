//! Rootless recovery-directory save contract: generated files and injected paths only.
use super::*;
use std::fs;

mod controls;

fn edit(doc: &mut Document, value: u8) {
    doc.editor
        .apply("Generated rootless save edit", |project| {
            project.settings.background[0] = value;
            Ok::<_, ()>(())
        })
        .unwrap();
}

fn catalog(root: &Path) -> Vec<PathBuf> {
    let directories = vec![root.join("current-autosave"), root.join("legacy-autosave")];
    for directory in &directories {
        fs::create_dir(directory).unwrap();
    }
    directories
}

fn rootless(directory: &Path) {
    assert!(
        !directory.join(".ct-autosave-owners").exists(),
        "the fixture must reach Save without precreating recovery authority"
    );
}

fn saved_bytes(doc: &Document, path: &Path) -> Vec<u8> {
    doc.root_project()
        .to_json(path.parent())
        .unwrap()
        .into_bytes()
}

fn ordinary_open_save_in_designated_directory(index: usize) {
    let temporary = tempfile::tempdir().unwrap();
    let directories = catalog(temporary.path());
    let path = directories[index].join("earlier-session.ctproj");
    Project::default().save(&path).unwrap();
    assert_eq!(autosave_files_in(&directories), vec![path.clone()]);
    rootless(&directories[index]);
    let mut doc = Document::open(&path).unwrap();
    edit(&mut doc, 79);
    let expected = doc.root_project().clone();
    let revision = doc.editor.revision();
    let undo = doc.editor.undo_id();
    let expected_bytes = saved_bytes(&doc, &path);
    doc.save_as_in_recovery_directories(&path, &directories)
        .unwrap();
    assert_eq!(fs::read(&path).unwrap(), expected_bytes);
    assert_eq!(Project::load(&path).unwrap(), expected);
    assert_eq!(doc.path.as_ref(), Some(&path));
    assert!(!doc.is_dirty());
    assert_eq!(doc.editor.revision(), revision);
    assert_eq!(doc.editor.undo_id(), undo);
    assert!(doc.editor.undo());
    assert_eq!(doc.root_project(), &Project::default());
    assert!(doc.is_dirty());
    assert!(doc.editor.redo());
    assert_eq!(doc.root_project(), &expected);
    assert!(!doc.is_dirty());
    assert!(
        autosave_files_in(&directories).is_empty(),
        "ordinary Save in a designated rootless recovery directory must retire recovery eligibility"
    );
    assert!(Document::from_recovery(&path).is_err());
    doc.discard_autosave();
    assert_eq!(fs::read(&path).unwrap(), expected_bytes);
}

#[test]
fn ordinary_open_save_in_rootless_current_directory_is_not_disposable() {
    ordinary_open_save_in_designated_directory(0);
}

#[test]
fn ordinary_open_save_in_rootless_legacy_directory_is_not_disposable() {
    ordinary_open_save_in_designated_directory(1);
}

#[test]
fn fresh_explicit_save_into_rootless_designated_directory_is_an_ordinary_project() {
    let temporary = tempfile::tempdir().unwrap();
    let directories = catalog(temporary.path());
    let path = directories[1].join("user-chosen-project.ctproj");
    let mut doc = Document::new(Project::default(), None);
    edit(&mut doc, 67);
    rootless(&directories[1]);
    doc.save_as_in_recovery_directories(&path, &directories)
        .unwrap();
    assert_eq!(fs::read(&path).unwrap(), saved_bytes(&doc, &path));
    assert!(!doc.is_dirty());
    assert_eq!(doc.path.as_ref(), Some(&path));
    assert!(
        Document::recovery_offer(&path).unwrap().is_none(),
        "an explicitly saved project must not become a new recovery offer"
    );
    assert!(Document::from_recovery(&path).is_err());
}

#[test]
fn repeated_saves_of_rootless_origin_retain_saved_authority_and_history() {
    let temporary = tempfile::tempdir().unwrap();
    let directories = catalog(temporary.path());
    let path = directories[0].join("saved-again.ctproj");
    Project::default().save(&path).unwrap();
    let mut first = Document::open(&path).unwrap();
    edit(&mut first, 81);
    rootless(&directories[0]);
    first
        .save_as_in_recovery_directories(&path, &directories)
        .unwrap();
    drop(first);
    let mut reopened = Document::open(&path).unwrap();
    let prior = reopened.root_project().clone();
    edit(&mut reopened, 93);
    let expected = reopened.root_project().clone();
    let undo = reopened.editor.undo_id();
    reopened
        .save_as_in_recovery_directories(&path, &directories)
        .unwrap();
    assert_eq!(fs::read(&path).unwrap(), saved_bytes(&reopened, &path));
    assert_eq!(reopened.editor.undo_id(), undo);
    assert!(!reopened.is_dirty());
    assert!(reopened.editor.undo());
    assert_eq!(reopened.root_project(), &prior);
    assert!(reopened.editor.redo());
    assert_eq!(reopened.root_project(), &expected);
    assert!(!reopened.is_dirty());
    assert!(
        Document::from_recovery(&path).is_err(),
        "repeated ordinary saves must preserve exclusion from recovery"
    );
}

#[test]
fn stale_presave_offer_cannot_discard_the_new_ordinary_save() {
    let temporary = tempfile::tempdir().unwrap();
    let directories = catalog(temporary.path());
    let path = directories[1].join("previously-offered.ctproj");
    Project::default().save(&path).unwrap();
    let offered = Document::recovery_offer(&path).unwrap().unwrap();
    rootless(&directories[1]);
    let mut doc = Document::open(&path).unwrap();
    edit(&mut doc, 47);
    doc.save_as_in_recovery_directories(&path, &directories)
        .unwrap();
    let expected = fs::read(&path).unwrap();
    assert!(Document::discard_offered(&path, &offered).is_err());
    assert_eq!(fs::read(&path).unwrap(), expected);
    assert!(!doc.is_dirty());
    assert_eq!(Project::load(&path).unwrap(), *doc.root_project());
}

#[test]
fn unrelated_ordinary_directory_remains_metadata_free_with_a_recovery_catalog() {
    let temporary = tempfile::tempdir().unwrap();
    let directories = catalog(temporary.path());
    let ordinary = temporary.path().join("ordinary-projects");
    fs::create_dir(&ordinary).unwrap();
    let path = ordinary.join("ordinary.ctproj");
    Project::default().save(&path).unwrap();
    let mut doc = Document::open(&path).unwrap();
    edit(&mut doc, 58);
    doc.save_as_in_recovery_directories(&path, &directories)
        .unwrap();
    assert_eq!(fs::read(&path).unwrap(), saved_bytes(&doc, &path));
    assert!(!doc.is_dirty());
    assert_eq!(fs::read_dir(&ordinary).unwrap().count(), 1);
    rootless(&ordinary);
    for directory in &directories {
        rootless(directory);
    }
    assert!(autosave_files_in(&directories).is_empty());
}

#[test]
fn lexical_parent_alias_does_not_hide_a_rootless_recovery_destination() {
    let temporary = tempfile::tempdir().unwrap();
    let directories = catalog(temporary.path());
    let path = directories[1].join("aliased.ctproj");
    Project::default().save(&path).unwrap();
    let alias = directories[1].join(".").join(path.file_name().unwrap());
    assert!(same_file::is_same_file(&path, &alias).unwrap());
    let mut doc = Document::open(&path).unwrap();
    edit(&mut doc, 61);
    rootless(&directories[1]);
    doc.save_as_in_recovery_directories(&alias, &directories)
        .unwrap();
    assert_eq!(fs::read(&path).unwrap(), saved_bytes(&doc, &alias));
    assert_eq!(doc.path.as_ref(), Some(&alias));
    assert!(!doc.is_dirty());
    assert!(
        autosave_files_in(&directories).is_empty(),
        "the actual destination parent determines recovery-directory recognition"
    );
}
