use super::*;

pub(super) fn run() {
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    let fixture = Fixture::install(&mut h);
    focus_lane(&mut h, TARGET);
    let lane = fixture.lane_label(&mut h, TARGET);
    h.get_by_role_and_label(Role::Button, &lane).click();
    h.run_idle();
    let original = fixture.cue(&mut h, TARGET);
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();

    // Cross a sorted neighbor, retaining the captured CaptionId and local fade.
    let center = h.get_by_role_and_label(Role::Button, &lane).rect().center();
    drag_between(&mut h, center, center + egui::vec2(360.0, 0.0));
    h.run_idle();
    let moved = fixture.cue(&mut h, TARGET);
    assert_eq!(moved.start, original.start + Time::from_seconds(3.0));
    assert_eq!(moved.end, original.end + Time::from_seconds(3.0));
    assert_eq!(moved.fade, original.fade);
    only_this_cue(&mut h, &before, &moved);
    let after_move = app(&mut h).root_project().clone();
    history(&mut h, Action::Undo, &before);
    assert_eq!(
        app(&mut h).doc.editor.undo_id(),
        undo,
        "one move is one Undo"
    );
    history(&mut h, Action::Redo, &after_move);
    history(&mut h, Action::Undo, &before);

    let edge = h
        .get_by_role_and_label(Role::Button, &lane)
        .rect()
        .left_center()
        + egui::vec2(2.0, 0.0);
    drag_between(&mut h, edge, edge + egui::vec2(12.0, 0.0));
    h.run_idle();
    let trimmed = fixture.cue(&mut h, TARGET);
    assert_eq!(trimmed.start, original.start + Time::from_millis(100));
    assert_eq!(trimmed.end, original.end);
    assert_eq!(
        trimmed.fade.as_ref().unwrap().opacity_at(Time::ZERO),
        0.5,
        "left trim keeps the already elapsed half-entry phase"
    );
    only_this_cue(&mut h, &before, &trimmed);
    let after_trim = app(&mut h).root_project().clone();
    history(&mut h, Action::Undo, &before);
    assert_eq!(
        app(&mut h).doc.editor.undo_id(),
        undo,
        "one edge trim is one Undo"
    );
    history(&mut h, Action::Redo, &after_trim);
    history(&mut h, Action::Undo, &before);

    // Editing the late selected row must use its ID, not a visible-row index.
    let label = fixture.row_label(&mut h, TARGET);
    assert!(painted_row(&h, &label).is_some());
    h.get_by_role_and_label(Role::Button, &label).click();
    h.run_idle();
    let text = tr("cap-text");
    h.get_by_label(&text).scroll_to_me();
    h.run_idle();
    assert_eq!(
        h.get_by_label(&text).value().as_deref(),
        Some(original.text.as_str())
    );
    h.get_by_label(&text).click();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.get_by_label(&text)
        .type_text("Edited late cue Ω\nOnly this cue changes.");
    h.run_idle();
    app(&mut h).finish_live_edit();
    let edited = fixture.cue(&mut h, TARGET);
    assert_eq!(edited.text, "Edited late cue Ω\nOnly this cue changes.");
    assert_eq!(edited.fade, original.fade);
    assert_eq!((edited.start, edited.end), (original.start, original.end));
    only_this_cue(&mut h, &before, &edited);
    let after_text = app(&mut h).root_project().clone();
    history(&mut h, Action::Undo, &before);
    assert_eq!(
        app(&mut h).doc.editor.undo_id(),
        undo,
        "one typing gesture is one Undo"
    );
    history(&mut h, Action::Redo, &after_text);
    history(&mut h, Action::Undo, &before);
    fixture.assert_import(&mut h);
}

fn only_this_cue(h: &mut Harness<'static, Option<EditorApp>>, before: &Project, changed: &Caption) {
    let mut expected = before.clone();
    *expected.timeline.captions.cue_mut(changed.id).unwrap() = changed.clone();
    expected.timeline.captions.sort();
    assert!(
        app(h).root_project() == &expected,
        "the target ID changes without corrupting a neighbor, import metadata, or another timeline field"
    );
}

fn history(h: &mut Harness<'static, Option<EditorApp>>, action: Action, expected: &Project) {
    app(h).state.run(action);
    h.run_idle();
    assert!(
        app(h).root_project() == expected,
        "one gesture is one history step"
    );
}
