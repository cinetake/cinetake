use super::*;

#[test]
fn possible_filler_navigation_still_requires_an_explicit_reviewed_cut_and_undo() {
    if crate::isolated_ui_test::run() {
        return;
    }
    use egui::accesskit::Role;
    use egui_kittest::{Harness, kittest::Queryable};

    let mut fixture = Fixture::new();
    let record = &mut fixture.record;
    record.analysis.segments[0].original_text = "red um blue".into();
    // Reviewed text must have no effect on findings from the original words.
    record.analysis.segments[0].reviewed_text = "red green blue".into();
    let anchors = &mut record.analysis.word_points.as_mut().unwrap().anchors;
    anchors[1].byte_end = 6;
    anchors[2].byte_start = 7;
    anchors[2].byte_end = 11;
    record.validate().unwrap();
    let candidate = record.word_ids[1];
    let mut h = Harness::builder()
        .with_size(egui::vec2(1000.0, 1600.0))
        .build_ui_state(
            |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| fixture.app(ui.ctx()));
                update(app, ui.ctx());
                panel::contents(ui, app);
            },
            None,
        );
    h.run_steps(3);
    h.get_by_label(&ct_i18n::tr("transcript-filler-help"));
    let label = ct_i18n::tr!("transcript-filler-word", word = "um");
    h.get_by_role_and_label(Role::Button, &label);
    assert!(!can_seek(h.state().as_ref().unwrap(), candidate));
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-verify"))
        .click();
    h.run_steps(2);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while h
        .state()
        .as_ref()
        .unwrap()
        .transcription_review
        .transcripts
        .job
        .is_some()
    {
        h.run_steps(1);
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
    let app = h.state().as_ref().unwrap();
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    assert!(can_seek(app, candidate));
    h.get_by_role_and_label(Role::Button, &label).click();
    h.run_steps(2);
    let app = h.state().as_ref().unwrap();
    assert_eq!(app.transcription_review.transcripts.word, Some(candidate));
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert_eq!(*app.root_project(), before);
    assert!(reviewed_cut::panel_view(app).is_none());

    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-cut-title"))
        .click();
    h.run_steps(2);
    let ctx = h.ctx.clone();
    let app = h.state_mut().as_mut().unwrap();
    let review = reviewed_cut::panel_view(app).unwrap();
    assert_eq!((review.start, review.end), (None, None));
    assert!(!reviewed_cut::apply(app, &ctx));
    assert!(reviewed_cut::set_boundary(
        app,
        reviewed_cut::Boundary::Start,
        Time::from_millis(3100),
    ));
    assert!(!reviewed_cut::apply(app, &ctx));
    assert!(reviewed_cut::set_boundary(
        app,
        reviewed_cut::Boundary::End,
        Time::from_millis(3200),
    ));
    assert!(!reviewed_cut::apply(app, &ctx));
    assert!(reviewed_cut::confirm(app, true));
    assert!(reviewed_cut::apply(app, &ctx));
    assert_ne!(app.doc.editor.undo_id(), undo);
    assert_ne!(*app.root_project(), before);
    assert!(app.doc.editor.undo());
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert_eq!(*app.root_project(), before);
    assert_eq!(
        std::fs::read(&fixture.path).unwrap(),
        b"owned generated hash input; never decoded or played"
    );
}
