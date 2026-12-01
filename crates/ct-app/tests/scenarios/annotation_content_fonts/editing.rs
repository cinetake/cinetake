//! Each input route owns a fresh context: paste is not primed by prior typing.
use super::*;
use ct_model::{ClipId, ClipSource, Project};

#[path = "editing/checks.rs"]
mod checks;
use checks::{changed, history, missing};
#[path = "editing/fixture.rs"]
mod fixture;

const ORIGINAL: &str = "ASCII annotation heading\nASCII editable body";
const ENTERED: &str = "ASCII annotation heading\n日本語";

pub(super) fn run(paste: bool) {
    host_fonts();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let mut h = harness_with_playback(language, ThemeChoice::Dark, false);
        h.run_idle();
        let id = fixture::install(&mut h);
        h.run_idle();
        let name = ct_i18n::tr("prop-text");
        assert_eq!(h.query_all_by_role(Role::MultilineTextInput).count(), 1);
        h.get_by_role_and_label(Role::MultilineTextInput, &name)
            .scroll_to_me();
        h.run_idle();
        let field = h.get_by_role_and_label(Role::MultilineTextInput, &name);
        assert_eq!(field.value().as_deref(), Some(ORIGINAL));
        assert!(painted(&h, ORIGINAL, field.rect()));
        assert!(
            !missing(&h).is_empty(),
            "fresh {} context must not already have the optional Japanese glyphs",
            language.code()
        );
        let before = app(&mut h).root_project().clone();
        let document = app(&mut h).doc.instance_id();
        let undo = app(&mut h).doc.editor.undo_id();
        assert!(undo.is_some(), "fixture creates real prior history");
        assert!(app(&mut h).doc.editor.redo_id().is_none());
        assert!(app(&mut h).doc.editor.path().is_empty());
        let playhead = app(&mut h).state.playhead;
        let dirty = app(&mut h).doc.is_dirty();

        h.get_by_role_and_label(Role::MultilineTextInput, &name)
            .click();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        if paste {
            // Generated event payload; never read or write the system clipboard.
            h.event(egui::Event::Paste(ENTERED.into()));
        } else {
            h.get_by_role_and_label(Role::MultilineTextInput, &name)
                .type_text(ENTERED);
        }
        h.run_idle();
        h.step();
        h.run_idle();
        app(&mut h).finish_live_edit();
        let after = changed(&mut h, &before, id, language);
        let edited_undo = app(&mut h).doc.editor.undo_id();
        assert_ne!(edited_undo, undo);
        assert!(app(&mut h).doc.editor.redo_id().is_none());
        let route = if paste { "paste" } else { "typing" };
        screenshot(
            &mut h,
            &format!("phase13-annotation-first-{route}-{suffix}"),
        );

        history(&mut h, Action::Undo, &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo, "one input gesture");
        assert_eq!(app(&mut h).doc.editor.redo_id(), edited_undo);
        history(&mut h, Action::Redo, &after);
        assert_eq!(app(&mut h).doc.editor.undo_id(), edited_undo);
        changed(&mut h, &before, id, language);
        history(&mut h, Action::Undo, &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
        assert_eq!(app(&mut h).doc.instance_id(), document);
        assert!(app(&mut h).doc.editor.path().is_empty());
        assert_eq!(app(&mut h).state.selection, vec![id]);
        assert_eq!(app(&mut h).state.playhead, playhead);
        assert_eq!(app(&mut h).doc.is_dirty(), dirty);
        assert_eq!(app(&mut h).settings.effective_language(), language);
        assert_eq!(ct_i18n::language(), language);
    }
}
