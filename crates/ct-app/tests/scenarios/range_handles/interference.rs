use super::*;

pub(super) fn flow() {
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    let id = install(&mut h);
    let marker = app(&mut h)
        .edit("Generated marker", |p| {
            Ok(p.timeline
                .add_marker(Time::from_seconds(2.0), "Interaction control"))
        })
        .unwrap();
    let pair = (Time::from_seconds(1.0), Time::from_seconds(4.0));
    configure(&mut h, pair, 120.0, 0.0);
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let y = grip(&h, true).center().y;
    let at = |h: &mut Harness<'static, Option<EditorApp>>, seconds: f64| {
        let x = app(h)
            .state
            .timeline
            .screen_pos(Time::from_seconds(seconds), 0, 3)
            .x;
        egui::pos2(x, y)
    };
    let ordinary = at(&mut h, 3.0);
    press_at(&mut h, ordinary);
    release_at(&mut h, ordinary);
    assert!(
        app(&mut h).state.timeline.range.is_none(),
        "ordinary ruler click still clears the range"
    );
    assert_eq!(app(&mut h).state.playhead, Time::from_seconds(3.0));
    assert_eq!(app(&mut h).state.selection, vec![id]);
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);

    let from = at(&mut h, 1.5);
    let to = at(&mut h, 3.5);
    drag_between_with(&mut h, from, to, Modifiers::SHIFT);
    h.run_idle();
    assert_eq!(
        app(&mut h).state.timeline.range,
        Some((Time::from_seconds(1.5), Time::from_seconds(3.5)))
    );
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);

    configure(&mut h, pair, 120.0, 0.0);
    let label = format!(
        "{}: Interaction control",
        ct_i18n::tr("marker-scope-timeline")
    );
    let from = h
        .get_by_role_and_label(Role::Button, &label)
        .rect()
        .center();
    drag_between(&mut h, from, from + egui::vec2(60.0, 0.0));
    h.run_idle();
    assert_eq!(
        app(&mut h)
            .project()
            .timeline
            .markers
            .iter()
            .find(|m| m.id == marker)
            .unwrap()
            .time,
        Time::from_seconds(2.5)
    );
    assert_eq!(app(&mut h).state.timeline.range, Some(pair));
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);

    let track_count = app(&mut h).project().timeline.tracks.len();
    let from = app(&mut h)
        .state
        .timeline
        .screen_pos(Time::from_seconds(8.0), 0, track_count)
        - egui::vec2(1.0, 0.0);
    let to = app(&mut h)
        .state
        .timeline
        .screen_pos(Time::from_seconds(7.5), 0, track_count);
    drag_between(&mut h, from, to);
    h.run_idle();
    assert_eq!(
        app(&mut h).project().timeline.clip(id).unwrap().duration,
        Time::from_seconds(7.5)
    );
    assert_eq!(app(&mut h).state.timeline.range, Some(pair));
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
}
