use super::*;

pub fn flow() {
    use ct_model::{Annotation, Time, Track};
    use egui::accesskit::Role;
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    let id = app(&mut h)
        .add_annotation(Annotation::text("Track fixture"), Some(0), Time::ZERO)
        .unwrap();
    app(&mut h).state.focused_track = 0;
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let toolbar_y = h.get_by_label("Timeline zoom").rect().center().y;
    app(&mut h).state.run(Action::TrackSettings);
    h.run_steps(3);
    h.run_idle();
    h.get_by_role_and_label(Role::TextInput, "Track name")
        .type_text("Cancelled name");
    h.run_idle();
    h.key_press(Key::Escape);
    h.run_idle();
    assert!(app(&mut h).state.track_settings.is_none());
    assert_eq!(app(&mut h).root_project(), &before);
    app(&mut h).state.run(Action::TrackSettings);
    h.run_steps(3);
    h.run_idle();
    h.get_by_role_and_label(Role::TextInput, "Track name")
        .type_text("Narration / Голос");
    h.run_idle();
    let center = h
        .get_by_role_and_label(Role::Slider, "Height (points)")
        .rect()
        .center();
    drag_between(&mut h, center, center + egui::vec2(30.0, 0.0));
    assert_eq!(
        app(&mut h).root_project(),
        &before,
        "the dialog edits a draft"
    );
    h.get_by_label("Apply track settings").click();
    h.run_idle();
    assert!(app(&mut h).state.track_settings.is_none());
    let changed = app(&mut h).root_project().clone();
    assert_eq!(
        h.get_by_label("Timeline zoom").rect().center().y,
        toolbar_y,
        "taller rows scroll inside the timeline instead of resizing the workspace"
    );
    assert_eq!(
        changed.timeline.tracks[0].name.as_deref(),
        Some("Narration / Голос")
    );
    assert!(changed.timeline.tracks[0].display_height() > Track::DEFAULT_HEIGHT as f32);
    assert_eq!(
        changed.timeline.tracks[0].clips,
        before.timeline.tracks[0].clips
    );
    let pos = app(&mut h)
        .state
        .timeline
        .screen_pos(Time::from_seconds(0.5), 0, 2);
    app(&mut h).state.selection.clear();
    h.hover_at(pos);
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    assert_eq!(
        app(&mut h).state.selection,
        [id],
        "hit testing follows the taller lane"
    );
    app(&mut h).state.run(Action::TrackSettings);
    h.run_steps(3);
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_steps(3);
        h.run_idle();
        screenshot(&mut h, &format!("phase10d-track-settings-{suffix}"));
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_steps(3);
    h.key_press(Key::Escape);
    h.run_idle();
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(
        app(&mut h).doc.editor.undo_id(),
        history,
        "name and height share one undo"
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &changed);
}
