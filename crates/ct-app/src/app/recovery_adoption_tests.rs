//! Recovery adoption and Save As own only private fixture files.
//! These tests call the real app recovery entry point without showing a UI.

use super::*;
use std::{fs, path::Path};

#[path = "recovery_adoption_tests/fixture.rs"]
mod fixture;
use fixture::{Fixture, Snapshot, app, change};

fn rejected(bytes: &[u8]) {
    let fixture = Fixture::new();
    fs::write(&fixture.source, bytes).unwrap();
    let mut app = app();
    change(&mut app.doc, 51);
    let before = Snapshot::of(&app);
    app.recover(&fixture.source);
    before.assert_unchanged(&app);
    assert!(
        app.state
            .notice
            .as_ref()
            .is_some_and(|notice| notice.is_error)
    );
    assert_eq!(
        fs::read(&fixture.source).expect("failed recovery must retain the original"),
        bytes,
    );
    drop(app);
    fixture.clean();
}

#[test]
fn corrupt_autosave_recovery_preserves_original_bytes_and_current_history() {
    rejected(b"{\"version\":10,\"timeline\":{\"tracks\":[");
}

#[test]
fn newer_autosave_recovery_preserves_original_bytes_and_current_history() {
    let mut json = serde_json::to_value(Project::default()).unwrap();
    json["version"] = serde_json::json!(ct_model::project::PROJECT_VERSION + 1);
    let bytes = serde_json::to_vec_pretty(&json).unwrap();
    assert!(matches!(
        Project::from_json(std::str::from_utf8(&bytes).unwrap(), None),
        Err(ct_model::ProjectError::TooNew(_))
    ));
    rejected(&bytes);
}

#[test]
fn recovered_project_remains_durable_before_first_periodic_autosave() {
    let fixture = Fixture::new();
    let expected = fixture.write_project();
    let bytes = fs::read(&fixture.source).unwrap();
    let mut app = app();
    app.recover(&fixture.source);
    assert_eq!(app.root_project(), &expected);
    assert!(app.doc.is_dirty());
    assert!(app.doc.path.is_none());
    assert!(app.doc.editor.undo_id().is_some());
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &Project::default());
    assert!(!app.doc.editor.undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    // No frame, timer advance, Save or checkpoint has run. Dropping the process
    // state models a second crash before the ordinary 90-second interval.
    drop(app);
    assert_eq!(
        fs::read(&fixture.source).expect("adoption must not erase the only durable copy"),
        bytes,
    );
    assert_eq!(crate::document::recover(&fixture.source).unwrap(), expected);
    fixture.clean();
}

#[test]
fn undoing_the_recovery_keeps_the_work_unsaved_and_its_checkpoint() {
    let fixture = Fixture::new();
    let expected = fixture.write_project();
    let bytes = fs::read(&fixture.source).unwrap();
    let mut app = app();
    app.recover(&fixture.source);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &Project::default());
    assert!(
        app.doc.is_dirty(),
        "the empty project before Recover was never saved"
    );
    // An autosave pass must not take the undo for a return to saved work.
    app.doc.autosave_if_due();
    assert_eq!(
        fs::read(&fixture.source).expect("the only durable copy is kept"),
        bytes,
    );
    // Leaving the document asks first instead of dropping the recovered work.
    app.request(Pending::NewProject);
    assert_eq!(app.state.pending, Some(Pending::NewProject));
    app.state.pending = None;
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    drop(app);
    assert_eq!(fs::read(&fixture.source).unwrap(), bytes);
    fixture.clean();
}

#[test]
fn failed_save_after_recovery_retains_the_owned_source_and_unsaved_state() {
    let fixture = Fixture::new();
    let expected = fixture.write_project();
    let bytes = fs::read(&fixture.source).unwrap();
    let mut app = app();
    app.recover(&fixture.source);
    let before = Snapshot::of(&app);
    let blocker = fixture.root().join("not-a-directory");
    fs::write(&blocker, b"Preserve unrelated blocker").unwrap();
    assert!(app.doc.save_as(&blocker.join("saved.ctproj")).is_err());
    before.assert_unchanged(&app);
    assert!(app.doc.is_dirty());
    assert_eq!(app.root_project(), &expected);
    assert_eq!(
        fs::read(&fixture.source).expect("failed Save must retain recovery data"),
        bytes,
    );
    assert_eq!(fs::read(blocker).unwrap(), b"Preserve unrelated blocker");
    drop(app);
    fixture.clean();
}

#[test]
fn successful_save_elsewhere_cleans_only_the_adopted_recovery_source() {
    let fixture = Fixture::new();
    let expected = fixture.write_project();
    let unrelated = fixture.root().join("unrelated-recovery.ctproj");
    fs::write(&unrelated, b"Other recovery source").unwrap();
    let mut app = app();
    app.recover(&fixture.source);
    assert!(
        fixture.source.is_file(),
        "source is retained until durable Save"
    );
    let saved = fixture.root().join("Saved project Ä.ctproj");
    app.doc.save_as(&saved).unwrap();
    assert_eq!(Project::load(&saved).unwrap(), expected);
    assert!(!app.doc.is_dirty());
    assert!(!fixture.source.exists());
    assert_eq!(fs::read(unrelated).unwrap(), b"Other recovery source");
    drop(app);
    fixture.clean();
}

fn save_over_source(fixture: &Fixture, destination: &Path) {
    let expected = fixture.write_project();
    let mut app = app();
    app.recover(&fixture.source);
    app.doc.save_as(destination).unwrap();
    assert_eq!(
        Project::load(destination).expect("autosave cleanup cannot delete the saved file"),
        expected,
    );
    assert_eq!(Project::load(&fixture.source).unwrap(), expected);
    assert!(!app.doc.is_dirty());
    let saved_bytes = fs::read(destination).unwrap();

    // A promoted autosave must get a different future checkpoint identity too.
    // Merely clearing has_autosave would let the next edit overwrite this Save.
    change(&mut app.doc, 93);
    let dirty = app.root_project().clone();
    assert_ne!(dirty, expected);
    app.doc
        .checkpoint_recovery_in(fixture.source.parent().unwrap())
        .unwrap();
    assert_eq!(fs::read(destination).unwrap(), saved_bytes);
    let copies: Vec<_> = fs::read_dir(fixture.source.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file() && path != &fixture.source)
        .collect();
    assert_eq!(
        copies.len(),
        1,
        "the dirty project gets one distinct owned checkpoint"
    );
    assert_eq!(crate::document::recover(&copies[0]).unwrap(), dirty);
    app.doc.discard_autosave();
    assert!(!copies[0].exists());
    assert_eq!(fs::read(destination).unwrap(), saved_bytes);
    assert_eq!(Project::load(&fixture.source).unwrap(), expected);
    drop(app);
}

#[test]
fn saving_to_the_recovery_path_rotates_future_autosave_ownership() {
    let fixture = Fixture::new();
    save_over_source(&fixture, &fixture.source);
    fixture.clean();
}

#[test]
fn saving_through_relative_or_dot_aliases_preserves_the_promoted_file() {
    for relative in [false, true] {
        let fixture = Fixture::new();
        let destination = if relative {
            fixture.relative_source()
        } else {
            fixture
                .source
                .parent()
                .unwrap()
                .join(".")
                .join(fixture.source.file_name().unwrap())
        };
        save_over_source(&fixture, &destination);
        fixture.clean();
    }
}

#[cfg(any(windows, unix))]
#[test]
fn saving_through_a_directory_junction_or_symlink_keeps_the_saved_file() {
    let fixture = Fixture::new();
    let alias = fixture.directory_alias();
    save_over_source(&fixture, &alias.join(fixture.source.file_name().unwrap()));
    fixture.remove_directory_alias(&alias);
    fixture.clean();
}

#[test]
fn atomic_save_to_a_distinct_hardlink_cleans_the_old_recovery_name_only() {
    let fixture = Fixture::new();
    fixture.write_project();
    let destination = fixture.root().join("Saved hardlink.ctproj");
    fs::hard_link(&fixture.source, &destination).unwrap();
    assert_ne!(
        fixture.source.canonicalize().unwrap(),
        destination.canonicalize().unwrap()
    );
    let original = fs::read(&fixture.source).unwrap();
    let mut app = app();
    app.recover(&fixture.source);
    change(&mut app.doc, 107);
    let expected = app.root_project().clone();
    app.doc.save_as(&destination).unwrap();
    assert_ne!(fs::read(&destination).unwrap(), original);
    assert_eq!(Project::load(&destination).unwrap(), expected);
    assert!(
        !fixture.source.exists(),
        "atomic replacement gives the hardlink a distinct file"
    );
    assert!(!app.doc.is_dirty());
    drop(app);
    fixture.clean();
}

#[test]
fn explicit_discard_removes_only_the_adopted_recovery_source() {
    let fixture = Fixture::new();
    fixture.write_project();
    let unrelated = fixture
        .source
        .parent()
        .unwrap()
        .join("Other recovery.ctproj");
    fs::write(&unrelated, b"Preserve another document's recovery").unwrap();
    let mut app = app();
    app.recover(&fixture.source);
    assert!(fixture.source.is_file());
    let before = Snapshot::of(&app);

    app.doc.discard_autosave();

    assert!(!fixture.source.exists());
    before.assert_unchanged(&app);
    assert_eq!(
        fs::read(&unrelated).unwrap(),
        b"Preserve another document's recovery",
    );
    drop(app);
    fixture.clean();
}

#[test]
fn missing_adopted_source_does_not_expose_the_saved_file_to_later_checkpoint_cleanup() {
    let fixture = Fixture::new();
    let expected = fixture.write_project();
    let mut app = app();
    app.recover(&fixture.source);
    assert!(fixture.source.is_file());
    // Model a user moving/deleting the old recovery source after adoption. The
    // successful Save cannot establish its canonical identity anymore.
    fs::remove_file(&fixture.source).unwrap();
    let saved = fixture.root().join("Saved after missing recovery.ctproj");
    app.doc.save_as(&saved).unwrap();
    assert_eq!(Project::load(&saved).unwrap(), expected);
    assert!(!app.doc.is_dirty());
    let saved_bytes = fs::read(&saved).unwrap();

    change(&mut app.doc, 129);
    let dirty = app.root_project().clone();
    let checkpoint_directory = fixture.source.parent().unwrap();
    app.doc
        .checkpoint_recovery_in(checkpoint_directory)
        .unwrap();
    assert_eq!(fs::read(&saved).unwrap(), saved_bytes);
    let checkpoints: Vec<_> = fs::read_dir(checkpoint_directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .collect();
    assert_eq!(checkpoints.len(), 1);
    assert_ne!(
        checkpoints[0], fixture.source,
        "uncertain ownership gets a fresh path"
    );
    assert_eq!(crate::document::recover(&checkpoints[0]).unwrap(), dirty);

    app.doc.discard_autosave();
    assert!(!checkpoints[0].exists());
    assert_eq!(fs::read(&saved).unwrap(), saved_bytes);
    assert_eq!(Project::load(&saved).unwrap(), expected);
    assert_eq!(app.root_project(), &dirty);
    assert!(app.doc.is_dirty());
    drop(app);
    fixture.clean();
}

#[test]
fn startup_open_and_first_recovery_preserve_the_remaining_offers() {
    let first = Fixture::new();
    let second = Fixture::new();
    first.write_project();
    second.write_project();
    let startup = first.root().join("startup.ctproj");
    Project::default().save(&startup).unwrap();
    let mut app = app();
    app.state.recovery = vec![first.source.clone(), second.source.clone()];
    app.perform(Pending::Open(Some(startup)));
    assert!(app.can_offer_recovery());
    let offered = app.state.recovery.remove(0);
    app.recover(&offered);
    assert!(app.doc.is_dirty());
    assert_eq!(app.state.recovery, vec![second.source.clone()]);
    assert!(!app.can_offer_recovery());
    app.doc.save_as(&first.root().join("saved.ctproj")).unwrap();
    assert!(app.can_offer_recovery());
}
