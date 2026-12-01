//! Drive the actual recovery modal using only private generated project files.
use super::*;
use ct_model::Project;
use std::fs;

#[path = "autosave_recovery/delayed_offer.rs"]
mod delayed_offer;
#[path = "autosave_recovery/owner_modal.rs"]
mod owner_modal;
#[path = "autosave_recovery/promotion_modal.rs"]
mod promotion_modal;
#[path = "autosave_recovery/republication_modal.rs"]
mod republication_modal;

pub fn flow() {
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let broken = directory.path().join("Interrupted project Ä.ctproj");
        let bytes = b"{\"version\":10,\"timeline\":";
        fs::write(&broken, bytes).unwrap();
        let mut h = harness(language, ThemeChoice::Dark);
        h.run_idle();
        let original = app(&mut h).root_project().clone();
        let identity = app(&mut h).doc.instance_id();
        app(&mut h).state.recovery = vec![broken.clone()];
        h.run_idle();
        h.get_by_label(&ct_i18n::tr("recover-open")).click();
        h.run_idle();
        assert!(app(&mut h).state.recovery.is_empty());
        assert_eq!(app(&mut h).root_project(), &original);
        assert_eq!(app(&mut h).doc.instance_id(), identity);
        assert_eq!(fs::read(&broken).unwrap(), bytes);
        let notice = app(&mut h).state.notice.as_ref().unwrap().clone();
        assert!(notice.is_error);
        assert!(
            h.ctx
                .viewport_rect()
                .contains_rect(h.get_by_label(&notice.text).rect())
        );
        screenshot(&mut h, &format!("phase12-autosave-error-{suffix}"));

        let source = directory.path().join("Recoverable project Ä.ctproj");
        let mut project = Project::default();
        project.settings.background = [19, 41, 73, 255];
        fs::write(&source, project.to_json(None).unwrap()).unwrap();
        let expected = ct_app::document::recover(&source).unwrap();
        let retained = fs::read(&source).unwrap();
        app(&mut h).state.notice = None;
        app(&mut h).state.recovery = vec![source.clone()];
        h.run_idle();
        h.get_by_label(&ct_i18n::tr("recover-open")).click();
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &expected);
        assert!(app(&mut h).doc.is_dirty());
        assert!(app(&mut h).doc.path.is_none());
        assert_eq!(fs::read(&source).unwrap(), retained);
        screenshot(&mut h, &format!("phase12-autosave-adopted-{suffix}"));

        let saved = directory.path().join("Saved project.ctproj");
        app(&mut h).doc.save_as(&saved).unwrap();
        assert_eq!(Project::load(&saved).unwrap(), expected);
        assert!(!source.exists());
        assert_eq!(fs::read(&broken).unwrap(), bytes);
        app(&mut h).state.run(Action::Undo);
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &Project::default());
        assert!(!app(&mut h).doc.editor.can_undo());
        app(&mut h).state.run(Action::Redo);
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &expected);
        assert!(!app(&mut h).doc.is_dirty());
        drop(h);
        directory.close().unwrap();
    }
}
