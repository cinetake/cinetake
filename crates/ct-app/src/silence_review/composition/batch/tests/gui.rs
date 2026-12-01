//! One actual multi-range inclusion/apply/history/save route on native analysis.
use super::*;
use crate::silence_review::commands::Command;
use egui::accesskit::Role;
use egui_kittest::{Harness, kittest::Queryable};

#[test]
fn actual_mix_batch_includes_only_two_reviewed_ranges_and_saves_one_undo() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1000.0, 1400.0))
        .build_ui_state(
            |ui, app: &mut Option<EditorApp>| {
                let app = app.get_or_insert_with(|| fixture.app(ui.ctx()));
                crate::silence_review::update(app, ui.ctx());
                crate::silence_review::composition::panel::show(ui, app);
            },
            None,
        );
    h.run_steps(3);
    let before = history(h.state().as_ref().unwrap());
    h.get_by_label(&ct_i18n::tr("composition-silence-title"))
        .click();
    h.run_steps(20);
    let click = |h: &mut Harness<'_, Option<EditorApp>>, command: Command| {
        h.get_by_role_and_label(Role::Button, &command.label())
            .scroll_to_me();
        h.run_steps(20);
        h.get_by_role_and_label(Role::Button, &command.label())
            .click();
        h.run_steps(3);
    };
    click(&mut h, Command::CompositionAnalyze);
    let deadline = Instant::now() + Duration::from_secs(20);
    while h
        .state()
        .as_ref()
        .unwrap()
        .silence_review
        .composition
        .phase()
        == Phase::Pending
    {
        h.run_steps(1);
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert_eq!(
        h.state()
            .as_ref()
            .unwrap()
            .silence_review
            .composition
            .phase(),
        Phase::Ready
    );
    assert_eq!(marked_count(h.state().as_ref().unwrap()), 0);
    for (index, start, end) in [(0, ms(100), ms(900)), (2, ms(4100), ms(4900))] {
        let label = ct_i18n::tr!(
            "composition-silence-select",
            start = start.clock(),
            end = end.clock()
        );
        h.get_by_role_and_label(Role::Button, &label).scroll_to_me();
        h.run_steps(20);
        h.get_by_role_and_label(Role::Button, &label).click();
        h.run_steps(3);
        click(&mut h, Command::CompositionMark);
        assert!(
            marked_ranges(h.state().as_ref().unwrap())
                .any(|(saved, range)| saved == index && *range == (start..end))
        );
    }
    assert_eq!(marked_count(h.state().as_ref().unwrap()), 2);
    assert_eq!(history(h.state().as_ref().unwrap()), before);
    let mut expected = before.0.clone();
    expected
        .timeline
        .delete_range(ms(4100), ms(4900), None, true)
        .unwrap();
    expected
        .timeline
        .delete_range(ms(100), ms(900), None, true)
        .unwrap();
    click(&mut h, Command::CompositionApplyMarked);
    let app = h.state_mut().as_mut().unwrap();
    assert_eq!(app.root_project(), &expected);
    assert_eq!(marked_count(app), 0);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before.0);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
    let saved = fixture.directory.path().join("reviewed-mix-batch.ctproj");
    app.doc.save_as(&saved).unwrap();
    assert_eq!(Document::open(&saved).unwrap().root_project(), &expected);
    fixture.unchanged();
}
