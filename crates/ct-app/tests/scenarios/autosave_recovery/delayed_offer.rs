//! An orphan can become an ordinary saved project while its startup offer is queued.
use super::*;
use ct_app::document::Document;

#[test]
fn saved_project_can_be_saved_again_while_an_older_offer_reaches_the_front() {
    let _guard = UI_SCENARIOS.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("Queued checkpoint.ctproj");
    let ordinary = dir.path().join("Second genuine orphan.ctproj");
    ct_model::Project::default().save(&source).unwrap();
    let mut orphan = ct_model::Project::default();
    orphan.settings.background[0] = 197;
    orphan.save(&ordinary).unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    let editor = app(&mut h).doc.instance_id();
    app(&mut h).state.recovery = vec![source.clone(), ordinary.clone()];
    // The startup queue already contains the legacy path. The GUI has not
    // presented it while the other instance claims it and saves in place.
    let mut document = Document::from_recovery(&source).unwrap();
    document.save_as(&source).unwrap();
    assert!(!document.is_dirty());
    h.run_idle();
    document
        .editor
        .apply("New ordinary edit", |project| {
            project.settings.background[0] = 129;
            Ok::<_, ()>(())
        })
        .unwrap();
    let edited = document.root_project().clone();
    document
        .save_as(&source)
        .expect("a queued recovery prompt must not obstruct ordinary Save of the promoted project");
    assert!(!document.is_dirty());
    assert_eq!(ct_model::Project::load(&source).unwrap(), edited);
    assert_eq!(app(&mut h).doc.instance_id(), editor);
    assert_eq!(
        app(&mut h).state.recovery,
        std::slice::from_ref(&ordinary),
        "retire the promoted path before its first presentation while keeping the genuine next offer"
    );
    h.run_idle();
    h.get_by_label(&ct_i18n::tr("recover-open")).click();
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &orphan);
    assert_ne!(app(&mut h).doc.instance_id(), editor);
    assert!(app(&mut h).doc.is_dirty() && app(&mut h).state.recovery.is_empty());
    assert_eq!(ct_model::Project::load(&source).unwrap(), edited);
    assert_eq!(ct_model::Project::load(&ordinary).unwrap(), orphan);
    drop(document);
    drop(h);
    dir.close().unwrap();
}
