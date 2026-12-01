//! Actual palette, buttons, virtualized reveal and existing dirty-draft consent.
use super::*;
use egui::{Key, Modifiers, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable};

#[test]
fn actual_palette_buttons_reveal_once_and_keep_or_discard_the_navigation_draft() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let fixture = Fixture::new();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1000.0, 1400.0))
        .build_ui_state(
            |ui, state: &mut Option<EditorApp>| {
                let ctx = ui.ctx().clone();
                let app = state.get_or_insert_with(|| {
                    let mut app = fixture.app(&ctx, false);
                    select_segment(&mut app, fixture.record.segment_ids[19]);
                    app
                });
                super::super::super::update(app, &ctx);
                super::super::super::panel::contents(ui, app);
                draft_switch::show(app, &ctx);
                crate::ui::palette::show(&ctx, app);
            },
            None,
        );
    h.run_steps(3);
    let before = unchanged(h.state().as_ref().unwrap());
    assert!(
        h.query_by_role_and_label(Role::Button, &fixture.label(20))
            .is_none()
    );
    let next = Command::NextSegment.label();
    let previous = Command::PreviousSegment.label();
    let mut palette = crate::ui::palette::PaletteState::default();
    palette.query = next.clone();
    h.state_mut().as_mut().unwrap().state.palette = Some(palette);
    h.run_steps(3);
    assert_eq!(
        crate::ui::palette::matches(h.state().as_ref().unwrap(), &next)
            .first()
            .unwrap()
            .label(),
        next
    );
    h.key_press(Key::Enter);
    h.run_steps(20);
    assert!(h.state().as_ref().unwrap().state.palette.is_none());
    assert_eq!(
        h.state()
            .as_ref()
            .unwrap()
            .transcription_review
            .transcripts
            .segment,
        Some(fixture.record.segment_ids[20])
    );
    h.get_by_role_and_label(Role::Button, &fixture.label(20));
    h.get_by_role_and_label(Role::Button, &previous).click();
    h.run_steps(20);
    assert_eq!(
        h.state()
            .as_ref()
            .unwrap()
            .transcription_review
            .transcripts
            .segment,
        Some(fixture.record.segment_ids[19])
    );
    let point = h
        .get_by_role_and_label(Role::Button, &fixture.label(19))
        .rect()
        .center();
    h.hover_at(point);
    h.run_steps(1);
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        phase: egui::TouchPhase::Move,
        delta: egui::vec2(0.0, 1000.0),
        modifiers: Modifiers::NONE,
    });
    h.run_steps(20);
    h.hover_at(egui::pos2(0.0, 0.0));
    h.run_steps(20);
    assert!(
        h.query_by_role_and_label(Role::Button, &fixture.label(19))
            .is_none(),
        "later manual scroll may leave the selected row"
    );
    assert!(
        h.state()
            .as_ref()
            .unwrap()
            .transcription_review
            .transcripts
            .segment_navigation
            .reveal
            .is_none()
    );

    // This is an unverified orphan record: retain an existing edited draft, but
    // never manufacture source verification merely to browse or protect it.
    h.state_mut()
        .as_mut()
        .unwrap()
        .transcription_review
        .transcripts
        .text = "Retained navigation draft".into();
    h.get_by_role_and_label(Role::Button, &next).click();
    h.run_steps(3);
    assert!(draft_switch::is_pending(h.state().as_ref().unwrap()));
    h.get_by_role_and_label(Role::Button, &ct_i18n::tr("transcript-draft-switch-keep"))
        .click();
    h.run_steps(3);
    let app = h.state().as_ref().unwrap();
    assert!(!draft_switch::is_pending(app));
    assert_eq!(
        app.transcription_review.transcripts.segment,
        Some(fixture.record.segment_ids[19])
    );
    assert_eq!(
        app.transcription_review.transcripts.text,
        "Retained navigation draft"
    );
    assert!(
        app.transcription_review
            .transcripts
            .segment_navigation
            .reveal
            .is_none()
    );
    assert_eq!(unchanged(app), before);
    h.get_by_role_and_label(Role::Button, &next).click();
    h.run_steps(3);
    h.get_by_role_and_label(
        Role::Button,
        &ct_i18n::tr("transcript-draft-switch-discard"),
    )
    .click();
    h.run_steps(20);
    let app = h.state().as_ref().unwrap();
    assert!(!draft_switch::is_pending(app));
    assert_eq!(
        app.transcription_review.transcripts.segment,
        Some(fixture.record.segment_ids[20])
    );
    assert_eq!(
        app.transcription_review.transcripts.text,
        fixture.record.analysis.segments[20].reviewed_text
    );
    assert_eq!(app.transcription_review.transcripts.search, "");
    assert!(app.transcription_review.transcripts.verified.is_none());
    assert!(app.transcription_review.transcripts.job.is_none());
    assert!(app.transcription_review.runtime.is_none());
    assert_eq!(unchanged(app), before);
    h.get_by_role_and_label(Role::Button, &fixture.label(20));
}
