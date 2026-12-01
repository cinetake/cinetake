//! Actual editing, row switches, modal choices and existing correction/Undo.
use super::*;
use egui::accesskit::Role;
use egui_kittest::{Harness, kittest::Queryable};

#[test]
fn actual_dirty_row_switch_keep_discard_then_correct_and_undo() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1000.0, 1400.0))
        .build_ui_state(
            |ui, state: &mut Option<EditorApp>| {
                let ctx = ui.ctx().clone();
                let app = state.get_or_insert_with(|| fixture.app(&ctx));
                super::super::super::update(app, &ctx);
                super::super::super::panel::contents(ui, app);
                super::super::show(app, &ctx);
            },
            None,
        );
    h.run_steps(3);
    let before = history(h.state().as_ref().unwrap());
    let verify_label = ct_i18n::tr("transcript-verify");
    h.get_by_role_and_label(Role::Button, &verify_label)
        .scroll_to_me();
    h.run_steps(20);
    h.get_by_role_and_label(Role::Button, &verify_label).click();
    h.run_steps(3);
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
    assert!(current(h.state().as_ref().unwrap()).is_some());
    h.get_by_role(Role::MultilineTextInput).click();
    h.run_steps(2);
    h.get_by_role(Role::MultilineTextInput)
        .type_text(" local draft");
    h.run_steps(3);
    let draft = h
        .state()
        .as_ref()
        .unwrap()
        .transcription_review
        .transcripts
        .text
        .clone();
    assert!(draft.contains("local draft"));
    assert_ne!(draft, "First reviewed segment");
    assert!(can_correct(h.state().as_ref().unwrap()));
    let second_label = format!(
        "{} · Second reviewed segment",
        Time::from_millis(1000).clock()
    );
    h.get_by_role_and_label(Role::Button, &second_label).click();
    h.run_steps(3);
    assert_eq!(
        h.state()
            .as_ref()
            .unwrap()
            .transcription_review
            .transcripts
            .text,
        draft
    );
    assert_eq!(history(h.state().as_ref().unwrap()), before);
    assert!(!can_correct(h.state().as_ref().unwrap()));
    assert!(!can_verify(h.state().as_ref().unwrap()));
    let keep = ct_i18n::tr("transcript-draft-switch-keep");
    h.get_by_role_and_label(Role::Button, &keep).click();
    h.run_steps(3);
    let app = h.state().as_ref().unwrap();
    assert!(!is_pending(app));
    assert_eq!(
        app.transcription_review.transcripts.segment,
        Some(fixture.first.segment_ids[0])
    );
    assert_eq!(app.transcription_review.transcripts.text, draft);
    assert!(can_correct(app));
    h.get_by_role_and_label(Role::Button, &second_label).click();
    h.run_steps(3);
    let discard_label = ct_i18n::tr("transcript-draft-switch-discard");
    h.get_by_role_and_label(Role::Button, &discard_label)
        .click();
    h.run_steps(3);
    let app = h.state().as_ref().unwrap();
    assert!(!is_pending(app));
    assert_eq!(
        app.transcription_review.transcripts.segment,
        Some(fixture.first.segment_ids[1])
    );
    assert_eq!(
        app.transcription_review.transcripts.text,
        "Second reviewed segment"
    );
    assert_eq!(history(app), before);
    assert_eq!(
        app.root_project()
            .transcripts
            .get(&fixture.first.id)
            .unwrap(),
        &fixture.first
    );
    h.get_by_role(Role::MultilineTextInput).click();
    h.run_steps(2);
    h.get_by_role(Role::MultilineTextInput)
        .type_text(" accepted correction");
    h.run_steps(3);
    let corrected = h
        .state()
        .as_ref()
        .unwrap()
        .transcription_review
        .transcripts
        .text
        .clone();
    assert!(corrected.contains("accepted correction"));
    let correction = ct_i18n::tr("transcript-correct");
    h.get_by_role_and_label(Role::Button, &correction).click();
    h.run_steps(3);
    let app = h.state_mut().as_mut().unwrap();
    let record = app
        .root_project()
        .transcripts
        .get(&fixture.first.id)
        .unwrap();
    assert_eq!(
        record.analysis.segments[0],
        fixture.first.analysis.segments[0]
    );
    assert_eq!(record.analysis.segments[1].reviewed_text, corrected);
    assert_eq!(
        record.analysis.segments[1].original_text,
        fixture.first.analysis.segments[1].original_text
    );
    assert_eq!(record.analysis.timing, fixture.first.analysis.timing);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before.0);
    assert!(!app.doc.editor.can_undo());
    fixture.unchanged();
}
