//! One actual Analyze -> range -> Apply/Undo/Redo/save flow on generated WAVs.
use super::*;
use egui::{accesskit::Role, vec2};
use egui_kittest::{Harness, kittest::Queryable};

#[test]
fn actual_composition_widgets_analyze_select_apply_undo_redo_and_save_reopen() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let mut h = Harness::builder()
        .with_size(vec2(900.0, 1000.0))
        .build_ui_state(
            |ui, app: &mut Option<EditorApp>| {
                let app = app.get_or_insert_with(|| fixture.app(ui.ctx()));
                super::super::super::runtime::update(app, ui.ctx());
                super::super::panel::show(ui, app);
            },
            None,
        );
    h.run_steps(3);
    let before = history(h.state().as_ref().unwrap());
    h.get_by_label(&ct_i18n::tr("composition-silence-title"))
        .click();
    h.run_steps(20);
    let analyze = ct_i18n::tr("composition-silence-analyze");
    h.get_by_role_and_label(Role::Button, &analyze)
        .scroll_to_me();
    h.run_steps(20);
    h.get_by_role_and_label(Role::Button, &analyze).click();
    h.run_steps(2);
    let deadline = Instant::now() + Duration::from_secs(20);
    while h.state().as_ref().unwrap().silence_review.composition.phase == Phase::Pending {
        h.run_steps(1);
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert_eq!(
        h.state().as_ref().unwrap().silence_review.composition.phase,
        Phase::Ready
    );
    assert_eq!(ranges(h.state().as_ref().unwrap()), [ms(2100)..ms(2900)]);
    assert_eq!(history(h.state().as_ref().unwrap()), before);
    let select = ct_i18n::tr!(
        "composition-silence-select",
        start = ms(2100).clock(),
        end = ms(2900).clock()
    );
    h.get_by_role_and_label(Role::Button, &select)
        .scroll_to_me();
    h.run_steps(20);
    h.get_by_role_and_label(Role::Button, &select).click();
    h.run_steps(3);
    assert_eq!(
        current_cut(h.state().as_ref().unwrap()),
        Ok(ms(2100)..ms(2900))
    );
    assert_eq!(history(h.state().as_ref().unwrap()), before);
    let mut expected = before.0.clone();
    expected
        .timeline
        .delete_range(ms(2100), ms(2900), None, true)
        .unwrap();
    let apply = ct_i18n::tr("composition-silence-apply");
    h.get_by_role_and_label(Role::Button, &apply).scroll_to_me();
    h.run_steps(20);
    h.get_by_role_and_label(Role::Button, &apply).click();
    h.run_steps(3);
    let app = h.state_mut().as_mut().unwrap();
    assert_eq!(app.root_project(), &expected);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before.0);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    let saved = fixture.directory.path().join("composition-quiet.ctproj");
    app.doc.save_as(&saved).unwrap();
    let reopened = crate::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &expected);
    assert_eq!(reopened.root_project().media, before.0.media);
    fixture.unchanged();
}
