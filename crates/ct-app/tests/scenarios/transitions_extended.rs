use super::*;

pub fn flow() {
    use ct_model::{
        Clip, ClipSource, Time,
        animation::Easing,
        transition::{Direction, TransitionKind},
    };
    use egui::accesskit::Role;
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    let ids = app(&mut h)
        .edit("Transition fixture", |project| {
            project.settings.canvas = [320, 180];
            let a = project.timeline.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(4.0),
                    ClipSource::Color([220, 40, 40, 255]),
                    Time::ZERO,
                    None,
                ),
            )?;
            let b = project.timeline.insert_clip(
                0,
                Clip::new(
                    Time::from_seconds(4.0),
                    Time::from_seconds(4.0),
                    ClipSource::Color([40, 80, 220, 255]),
                    Time::ZERO,
                    None,
                ),
            )?;
            Ok(vec![a, b])
        })
        .unwrap();
    app(&mut h).state.selection = ids.clone();
    app(&mut h).state.active_tool = ct_app::ui::tools::Tool::Transitions;
    app(&mut h).settings.show_tools = true;
    // Exercise command/history state away from the clip edges. The software test GPU
    // need not queue repeated full-canvas blur passes for each idle UI step.
    app(&mut h).state.playhead = Time::from_seconds(2.0);
    app(&mut h).state.timeline.request_fit();
    h.run_idle();
    h.get_by_role_and_label(Role::ComboBox, "Transition easing")
        .click();
    h.run_steps(2);
    h.get_by_label("Linear").click();
    h.run_steps(2);
    h.event(egui::Event::PointerMoved(egui::pos2(1000.0, 60.0)));
    h.run_idle();
    assert_eq!(app(&mut h).state.transitions.easing, Some(Easing::Linear));
    for kind in [
        TransitionKind::Iris,
        TransitionKind::Blur,
        TransitionKind::Cube(Direction::Left),
        TransitionKind::PageFlip(Direction::Left),
    ] {
        let name = ct_i18n::tr(ct_app::ui::transitions::kind_label(kind));
        h.get_by_role_and_label(Role::Button, &name).scroll_to_me();
        h.run_steps(3);
        let before = app(&mut h).project().clone();
        h.get_by_role_and_label(Role::Button, &name).click();
        h.run_steps(2);
        h.event(egui::Event::PointerMoved(egui::pos2(1000.0, 60.0)));
        h.run_idle();
        let transition = app(&mut h).project().timeline.tracks[0]
            .transition_between(0)
            .unwrap();
        assert!(transition.kind.same_family(kind));
        assert_eq!(transition.easing, Some(Easing::Linear));
        assert_eq!(transition.duration, Time::from_seconds(1.0));
        app(&mut h).state.run(Action::Undo);
        h.run_idle();
        assert_eq!(app(&mut h).project(), &before, "one click is one undo");
        app(&mut h).state.run(Action::Redo);
        h.run_idle();
    }
    // Direction choices are accessible even though their visual labels are arrows.
    h.get_by_label("Down").click();
    h.run_steps(2);
    h.event(egui::Event::PointerMoved(egui::pos2(1000.0, 60.0)));
    h.run_idle();
    assert_eq!(app(&mut h).state.transitions.direction, Direction::Down);
    let name = ct_i18n::tr("transition-cube");
    h.get_by_role_and_label(Role::Button, &name).click();
    h.run_steps(2);
    h.event(egui::Event::PointerMoved(egui::pos2(1000.0, 60.0)));
    h.run_idle();
    assert_eq!(
        app(&mut h).project().timeline.tracks[0]
            .transition_between(0)
            .unwrap()
            .kind,
        TransitionKind::Cube(Direction::Down)
    );
    let at = Time::from_seconds(4.0);
    app(&mut h).state.playhead = at;
    app(&mut h).player.seek(at);
    let track = &app(&mut h).project().timeline.tracks[0];
    for clip in &track.clips {
        let picture = ct_engine::composition::transition_effect(track, clip, at)
            .picture
            .unwrap();
        assert_eq!(
            picture.progress, 0.5,
            "screenshots show the active transition midpoint"
        );
    }
    h.run_idle();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("block1-transitions-{suffix}"));
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
}
