use super::*;

pub fn flow() {
    use ct_app::ui::tools::Tool;
    use ct_model::{Clip, ClipSource, Time};
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    let id = {
        let a = app(&mut h);
        let mut id = ct_model::ClipId(0);
        a.edit("Fixture", |p| {
            id = p.timeline.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(4.0),
                    ClipSource::Color([40, 140, 220, 255]),
                    Time::ZERO,
                    None,
                ),
            )?;
            let r = p.timeline.find(id).unwrap();
            p.timeline.tracks[r.track].clips[r.index]
                .transform
                .scale
                .value = 0.3;
            Ok(())
        });
        id
    };
    app(&mut h).state.selection = vec![id];
    app(&mut h).state.active_tool = Tool::Behaviors;
    app(&mut h).settings.show_tools = true;
    app(&mut h).state.playhead = Time::from_seconds(1.0);
    h.run_idle();
    h.get_by_label("Fade").click();
    h.run_idle();
    assert_eq!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .behaviors
            .len(),
        1
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .behaviors
            .is_empty()
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    h.get_by_label("Draw motion path").click();
    h.run_idle();
    let rect = app(&mut h).state.canvas.last_view;
    let from = rect.center() - egui::vec2(45.0, 25.0);
    let to = rect.center() + egui::vec2(45.0, 25.0);
    drag_between(&mut h, from, to);
    h.run_idle();
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .motion_path
            .as_ref()
            .is_some_and(|p| p.points.len() >= 2)
    );
    let path = app(&mut h)
        .project()
        .timeline
        .clip(id)
        .unwrap()
        .transform
        .motion_path
        .clone();
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .motion_path
            .is_none()
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .motion_path,
        path
    );
    let point = h.get_by_label("Path point 1").rect().center();
    drag_between(&mut h, point, point + egui::vec2(12.0, -10.0));
    h.run_idle();
    assert_ne!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .motion_path,
        path
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .motion_path,
        path
    );
    h.get_by_label("Edit perspective corners").click();
    h.run_idle();
    let before = app(&mut h)
        .project()
        .timeline
        .clip(id)
        .unwrap()
        .transform
        .corner_pin
        .clone();
    let corner = h
        .get_by_label("Perspective handle: Top left")
        .rect()
        .center();
    drag_between(&mut h, corner, corner + egui::vec2(14.0, 8.0));
    h.run_idle();
    assert_ne!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .corner_pin,
        before
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .corner_pin,
        before
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    h.get_by_label("Add corner keyframes").scroll_to_me();
    h.run_idle();
    h.get_by_label("Add corner keyframes").click();
    h.run_idle();
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .corner_pin
            .as_ref()
            .unwrap()
            .points
            .iter()
            .all(|p| p.is_animated())
    );
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("phase9-behaviors-path-corners-{suffix}"));
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
}
