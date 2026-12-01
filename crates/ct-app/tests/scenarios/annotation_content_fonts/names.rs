//! Separate naming regression: find the old control before asserting its name.
use super::*;

pub(super) fn run() {
    for language in [Language::English, Language::German, Language::Russian] {
        let mut h = harness_with_playback(language, ThemeChoice::Dark, false);
        h.run_idle();
        let text = "ASCII annotation heading\nASCII editable body";
        let id = app(&mut h)
            .add_annotation(Annotation::text(text), None, Time::from_seconds(1.0))
            .unwrap();
        app(&mut h).settings.show_tools = false;
        app(&mut h).settings.show_properties = true;
        let before = app(&mut h).root_project().clone();
        let revision = app(&mut h).doc.editor.revision();
        let undo = app(&mut h).doc.editor.undo_id();
        let redo = app(&mut h).doc.editor.redo_id();
        h.run_idle();
        assert_eq!(h.query_all_by_role(Role::MultilineTextInput).count(), 1);
        h.get_by_role(Role::MultilineTextInput).scroll_to_me();
        h.run_idle();
        let field = h.get_by_role(Role::MultilineTextInput);
        assert_eq!(field.value().as_deref(), Some(text));
        let area = field.rect();
        assert!(area.is_positive() && h.ctx.viewport_rect().contains_rect(area));
        assert!(painted(&h, text, area), "the actual textarea is visible");
        let name = ct_i18n::tr("prop-text");
        assert_eq!(
            field.accesskit_node().label().as_deref(),
            Some(name.as_str()),
            "the existing annotation textarea must expose its localized accessible name"
        );
        assert_eq!(
            h.get_by_role_and_label(Role::MultilineTextInput, &name)
                .value()
                .as_deref(),
            Some(text)
        );
        assert!(app(&mut h).root_project() == &before);
        assert_eq!(app(&mut h).state.selection, vec![id]);
        assert_eq!(app(&mut h).doc.editor.revision(), revision);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
        assert_eq!(app(&mut h).doc.editor.redo_id(), redo);
        assert_eq!(app(&mut h).settings.effective_language(), language);
        assert_eq!(ct_i18n::language(), language);
    }
}
