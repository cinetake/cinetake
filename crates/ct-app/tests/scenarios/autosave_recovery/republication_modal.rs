//! Once a different generation was published, a stale offer has no authority over it.
use super::*;
use ct_app::document::Document;

#[test]
fn stale_offer_cannot_remove_a_newer_orphan() {
    check("recover-discard");
}

#[test]
fn stale_offer_cannot_adopt_a_newer_orphan() {
    check("recover-open");
}

fn check(action: &str) {
    let _guard = UI_SCENARIOS.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Later checkpoint.ctproj");
    let mut first = ct_model::Project::default();
    first.settings.background[0] = 23;
    first.save(&path).unwrap();
    let original_bytes = std::fs::read(&path).unwrap();

    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    let active_document = app(&mut h).doc.instance_id();
    let active_project = app(&mut h).root_project().clone();
    let active_undo_id = app(&mut h).doc.editor.undo_id();
    let active_revision = app(&mut h).doc.editor.revision();
    app(&mut h).state.recovery = vec![path.clone()];
    h.run_idle();
    let label = ct_i18n::tr(action);
    assert!(h.get_by_label(&label).rect().is_positive());

    // A different editor has already claimed the old offer, updated its
    // recovery bytes in place using the ordinary atomic checkpoint publisher
    // and gone away without saving. A fresh offer should remain usable.
    let mut second = Document::from_recovery(&path).unwrap();
    second
        .editor
        .apply("New generation", |p| {
            p.settings.background[0] = 103;
            Ok::<_, ()>(())
        })
        .unwrap();
    let updated = second.root_project().clone();
    second.checkpoint_recovery_in(dir.path()).unwrap();
    assert!(second.is_dirty() && second.path.is_none());
    drop(second);
    let latest_bytes = std::fs::read(&path).unwrap();
    assert_ne!(latest_bytes, original_bytes);
    assert_eq!(ct_app::document::recover(&path).unwrap(), updated);

    h.get_by_label(&label).click();
    h.run_idle();
    assert_eq!(
        std::fs::read(&path).expect("stale displayed generation cannot delete the newer orphan"),
        latest_bytes
    );
    assert_eq!(
        app(&mut h).doc.instance_id(),
        active_document,
        "stale displayed generation cannot adopt the newer orphan"
    );
    assert_eq!(app(&mut h).doc.editor.undo_id(), active_undo_id);
    assert_eq!(app(&mut h).doc.editor.revision(), active_revision);
    assert_eq!(app(&mut h).root_project(), &active_project);
    assert!(app(&mut h).state.recovery.is_empty());
    drop(h);

    // The newer orphan was never promoted, dismissed or left actively owned.
    let mut fresh = Document::from_recovery(&path).expect("fresh adoption of the new orphan");
    assert_eq!(fresh.root_project(), &updated);
    assert!(fresh.is_dirty() && fresh.path.is_none());
    fresh.discard_autosave();
    assert!(!path.exists());
    drop(fresh);
    dir.close().unwrap();
}
