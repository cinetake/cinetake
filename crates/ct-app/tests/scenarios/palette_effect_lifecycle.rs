use super::*;
use ct_app::ui::{behaviors, project_props, properties, visual_fx};
use ct_model::{
    Clip, ClipSource, Time,
    behavior::{Behavior, BehaviorKind, BehaviorPhase},
};

fn search(h: &mut Harness<'static, Option<EditorApp>>, label: String) {
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    let palette = app(h).state.palette.as_mut().unwrap();
    palette.query = label;
    palette.selected = 0;
    h.run_idle();
}
fn run(h: &mut Harness<'static, Option<EditorApp>>, label: String) {
    search(h, label);
    h.key_press(Key::Enter);
    h.run_idle();
    assert!(app(h).state.palette.is_none());
}

pub fn flow() {
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    let id = app(&mut h)
        .edit("Effect command fixture", |project| {
            project.settings.canvas = [640, 360];
            let mut clip = Clip::new(
                Time::ZERO,
                Time::from_seconds(4.0),
                ClipSource::Color([35, 135, 220, 255]),
                Time::ZERO,
                None,
            );
            clip.transform.scale.value = 0.65;
            clip.effects.shadow = Some(ct_model::effects::DropShadow {
                offset: [37.0, 22.0],
                ..Default::default()
            });
            clip.transform.behaviors = vec![
                Behavior::new(BehaviorKind::Pop, BehaviorPhase::Entry, clip.duration),
                Behavior::new(BehaviorKind::Pop, BehaviorPhase::Entry, clip.duration),
            ];
            project.timeline.insert_clip(0, clip)
        })
        .unwrap();
    app(&mut h).state.selection = vec![id];
    app(&mut h).state.playhead = Time::from_seconds(1.0);
    h.run_idle();
    let before = app(&mut h).project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let remove = visual_fx::commands::Command::Remove(visual_fx::FxKind::Shadow);
    h.get_by_label(&remove.label()).scroll_to_me();
    h.run_idle();
    h.get_by_label(&remove.label()).click();
    h.run_idle();
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .effects
            .shadow
            .is_none()
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    run(&mut h, remove.label());
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .effects
            .shadow
            .is_none()
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &before);
    run(
        &mut h,
        properties::commands::Command::AddKey(properties::commands::Property::Scale).label(),
    );
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .transform
            .scale
            .has_keyframe_at(Time::from_seconds(1.0))
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &before);
    let behavior = behaviors::commands::Command::for_selection(app(&mut h))[1];
    run(&mut h, behavior.label());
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
    assert_eq!(app(&mut h).project(), &before);
    app(&mut h).edit_root("Watermark fixture", |project| {
        project.settings.watermark = Some(Default::default());
        Ok(())
    });
    let before_watermark = app(&mut h).root_project().clone();
    run(&mut h, project_props::commands::Command::Hide.label());
    assert!(
        !app(&mut h)
            .root_project()
            .settings
            .watermark
            .as_ref()
            .unwrap()
            .enabled
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before_watermark);
    let ctx = h.ctx.clone();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        search(&mut h, remove.label());
        h.run_steps(3);
        h.run_idle();
        screenshot(&mut h, &format!("block3c-palette-effects-{suffix}"));
        h.key_press(Key::Escape);
        h.run_idle();
    }
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
}
