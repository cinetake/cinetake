//! Actual modal actions against a previously offered file claimed by another editor.
use super::*;
use ct_app::document::Document;
use ct_model::Project;
use std::fs;

#[test]
fn autosave_owner_stale_discard_cannot_remove_another_editors_checkpoint() {
    let _guard = UI_SCENARIOS.lock().unwrap_or_else(|e| e.into_inner());
    stale_offer("recover-discard");
}

#[test]
fn autosave_owner_stale_open_cannot_replace_the_current_project() {
    let _guard = UI_SCENARIOS.lock().unwrap_or_else(|e| e.into_inner());
    stale_offer("recover-open");
}

fn stale_offer(button: &str) {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("Legacy autosave.ctproj");
    let mut p = Project::default();
    p.settings.background[0] = 83;
    p.save(&source).unwrap();
    let bytes = fs::read(&source).unwrap();

    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    app(&mut h)
        .edit("Independent active project", |p| {
            p.settings.background[0] = 37;
            Ok(())
        })
        .unwrap();
    let original = app(&mut h).root_project().clone();
    let owner = app(&mut h).doc.instance_id();
    let undo = app(&mut h).doc.editor.undo_id();
    let revision = app(&mut h).doc.editor.revision();
    app(&mut h).state.recovery = vec![source.clone()];
    h.run_idle();
    let prompt = ct_i18n::tr(button);
    assert!(h.get_by_label(&prompt).rect().is_positive());

    // The dialog was already presented. A discovery-only check cannot protect this action.
    let claimant = Document::from_recovery(&source).unwrap();
    assert_eq!(claimant.root_project(), &p);
    h.get_by_label(&prompt).click();
    h.run_idle();
    assert_eq!(
        fs::read(&source).expect("stale recovery action must preserve the active checkpoint"),
        bytes
    );
    assert_eq!(
        app(&mut h).doc.instance_id(),
        owner,
        "stale recovery action cannot adopt another editor's live project"
    );
    assert_eq!(app(&mut h).root_project(), &original);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    assert_eq!(app(&mut h).doc.editor.revision(), revision);
    assert!(app(&mut h).doc.is_dirty());
    assert_eq!(claimant.root_project(), &p);
    drop(claimant);
    drop(h);
    dir.close().unwrap();
}
