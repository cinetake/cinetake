//! Old modal offers must not delete or recover bytes promoted to a saved project.
use super::*;
use ct_app::document::Document;

#[test]
fn stale_autosave_offer_after_save_to_source_preserves_the_saved_project() {
    let _guard = UI_SCENARIOS.lock().unwrap_or_else(|e| e.into_inner());
    for button in ["recover-discard", "recover-open"] {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("Old checkpoint.ctproj");
        let mut project = ct_model::Project::default();
        project.settings.background[0] = 45;
        project.save(&source).unwrap();
        let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
        h.run_idle();
        let before = app(&mut h).root_project().clone();
        let doc_id = app(&mut h).doc.instance_id();
        let undo_id = app(&mut h).doc.editor.undo_id();
        app(&mut h).state.recovery = vec![source.clone()];
        h.run_idle();
        let label = ct_i18n::tr(button);
        assert!(
            h.get_by_label(&label).rect().is_positive(),
            "original offer must actually be visible"
        );

        let mut owner = Document::from_recovery(&source).unwrap();
        owner
            .editor
            .apply("Edit before promoting", |p| {
                p.settings.background[0] = 117;
                Ok::<_, ()>(())
            })
            .unwrap();
        owner.save_as(&source).unwrap();
        let promoted = owner.root_project().clone();
        assert_eq!(ct_model::Project::load(&source).unwrap(), promoted);
        assert!(!owner.is_dirty());
        drop(owner);
        let bytes = std::fs::read(&source).unwrap();

        h.get_by_label(&label).click();
        h.run_idle();
        assert_eq!(
            std::fs::read(&source)
                .expect("stale offer cannot delete an already promoted saved project"),
            bytes
        );
        assert_eq!(
            app(&mut h).doc.instance_id(),
            doc_id,
            "stale offer cannot adopt an already promoted saved project"
        );
        assert_eq!(app(&mut h).root_project(), &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo_id);
        assert!(
            app(&mut h).state.recovery.is_empty(),
            "stale modal must not trap the editor"
        );
        drop(h);
        dir.close().unwrap();
    }
}
