//! The actual edge pickers and searchable edge commands share one history contract.
use super::*;
use ct_app::ui::transitions::commands::Command;
use ct_model::animation::Easing;
use ct_model::transition::{Direction, Transition, TransitionKind};
use ct_model::{Clip, ClipSource, Edge, Time};
use egui::accesskit::Role;

fn choose(h: &mut Harness<'static, Option<EditorApp>>, side: Edge, name: &str) {
    let title = ct_i18n::tr(if side == Edge::Start {
        "palette-transition-start-title"
    } else {
        "palette-transition-end-title"
    });
    h.get_by_role_and_label(Role::ComboBox, &title)
        .scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(Role::ComboBox, &title).click();
    h.run_idle();
    h.get_by_role_and_label(Role::Button, name).scroll_to_me();
    h.run_idle();
    h.get_by_role_and_label(Role::Button, name).click();
    h.run_idle();
}

fn run(h: &mut Harness<'static, Option<EditorApp>>, command: Command) {
    app(h).state.run(Action::CommandPalette);
    h.run_idle();
    let label = command.label();
    app(h).state.palette.as_mut().unwrap().query = label.clone();
    h.run_idle();
    h.get_by_role_and_label(Role::Button, &label).click();
    h.run_idle();
    assert!(app(h).state.palette.is_none());
}

pub fn flow() {
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    let id = app(&mut h)
        .edit("Transition edge fixture", |project| {
            project.settings.canvas = [640, 360];
            let mut clip = Clip::new(
                Time::ZERO,
                Time::from_seconds(6.0),
                ClipSource::Color([35, 135, 220, 255]),
                Time::ZERO,
                None,
            );
            clip.transform.scale.value = 0.65;
            clip.transitions.start = Some(Transition {
                kind: TransitionKind::Slide(Direction::Up),
                duration: Time::from_millis(750),
                easing: Some(Easing::EaseIn),
            });
            clip.transitions.end = Some(Transition {
                kind: TransitionKind::PageFlip(Direction::Down),
                duration: Time::from_millis(1250),
                easing: Some(Easing::EaseOut),
            });
            project.timeline.insert_clip(0, clip)
        })
        .unwrap();
    app(&mut h).state.selection = vec![id];
    app(&mut h).state.playhead = Time::from_seconds(0.4);
    app(&mut h).settings.show_properties = true;
    app(&mut h).settings.show_tools = false;
    h.run_idle();
    let before = app(&mut h).project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    choose(&mut h, Edge::Start, "Push");
    let changed = app(&mut h).project().clone();
    let clip = changed.timeline.clip(id).unwrap();
    assert_eq!(
        clip.transitions.start.unwrap().kind,
        TransitionKind::Push(Direction::Up)
    );
    assert_eq!(
        clip.transitions.start.unwrap().duration,
        Time::from_millis(750)
    );
    assert_eq!(clip.transitions.start.unwrap().easing, Some(Easing::EaseIn));
    assert_eq!(
        clip.transitions.end,
        before.timeline.clip(id).unwrap().transitions.end
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    run(
        &mut h,
        Command::Kind(Edge::Start, TransitionKind::Push(Direction::Left)),
    );
    assert_eq!(app(&mut h).project(), &changed);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);

    choose(&mut h, Edge::End, "None");
    let removed = app(&mut h).project().clone();
    assert!(removed.timeline.clip(id).unwrap().transitions.end.is_none());
    assert_eq!(
        removed.timeline.clip(id).unwrap().transitions.start,
        before.timeline.clip(id).unwrap().transitions.start
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    run(&mut h, Command::Remove(Edge::End));
    assert_eq!(app(&mut h).project(), &removed);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);

    let ctx = h.ctx.clone();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        app(&mut h).set_language(&ctx, Some(language));
        h.run_steps(3);
        h.run_idle();
        app(&mut h).state.run(Action::CommandPalette);
        h.run_idle();
        app(&mut h).state.palette.as_mut().unwrap().query = ct_i18n::tr("transition-fade");
        h.run_idle();
        for edge in [Edge::Start, Edge::End] {
            let label = Command::Kind(edge, TransitionKind::Fade).label();
            assert!(h.get_all_by_label(&label).next().is_some(), "{label}");
        }
        h.run_steps(3);
        h.run_idle();
        screenshot(
            &mut h,
            &format!("block3c-palette-transition-edges-{suffix}"),
        );
        h.key_press(Key::Escape);
        h.run_idle();
    }
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
}
