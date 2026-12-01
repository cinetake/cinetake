use super::*;

pub fn flow() {
    use ct_app::ui::{groups, project_theme};
    use ct_model::project_theme::ThemePreset;
    use ct_model::{Annotation, ClipSource, Time};

    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h)
        .add_annotation(Annotation::text("Parent text"), Some(0), Time::ZERO)
        .unwrap();
    let nested = app(&mut h)
        .add_annotation(Annotation::text("Nested text"), Some(1), Time::ZERO)
        .unwrap();
    let group = app(&mut h)
        .edit("Theme fixture group", |p| p.timeline.group_clips(&[nested]))
        .unwrap();
    groups::open(app(&mut h), group);
    h.run_idle();
    let before = app(&mut h).root_project().clone();
    project_theme::open(app(&mut h));
    h.run_idle();
    h.get_by_label("Paper").click();
    h.run_idle();
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Font family")
        .click();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Font family")
        .type_text("Arial");
    h.run_idle();
    h.get_by_label("Apply theme").click();
    h.run_idle();
    let themed = app(&mut h).root_project().clone();
    assert_eq!(themed.theme.as_ref().unwrap().font, "Arial");
    assert_eq!(
        themed.theme.as_ref().unwrap().palette,
        ThemePreset::Paper.theme().palette
    );
    let annotations: Vec<_> = themed
        .timeline
        .clips_recursive()
        .into_iter()
        .filter_map(|clip| match &clip.source {
            ClipSource::Annotation(a) => Some(a),
            _ => None,
        })
        .collect();
    assert_eq!(annotations.len(), 2);
    assert!(
        annotations
            .iter()
            .all(|a| a.text.as_ref().unwrap().font == "Arial")
    );
    assert_eq!(
        app(&mut h).doc.editor.path(),
        [group],
        "applying a project theme keeps the focused group"
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &before,
        "palette/font changes in the draft become exactly one root undo step"
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &themed);

    let fresh = app(&mut h)
        .add_annotation(
            Annotation::text("Future text"),
            None,
            Time::from_seconds(5.0),
        )
        .unwrap();
    let ClipSource::Annotation(fresh) = &app(&mut h).project().timeline.clip(fresh).unwrap().source
    else {
        panic!("new annotation")
    };
    assert_eq!(fresh.text.as_ref().unwrap().font, "Arial");
    assert_eq!(
        fresh.text.as_ref().unwrap().color,
        ThemePreset::Paper.theme().palette.text
    );

    project_theme::open(app(&mut h));
    h.run_idle();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("phase10b-project-theme-{suffix}"));
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
    let styled = app(&mut h).root_project().timeline.clone();
    h.get_by_label("Stop using theme").click();
    h.run_idle();
    assert!(app(&mut h).root_project().theme.is_none());
    assert_eq!(
        app(&mut h).root_project().timeline,
        styled,
        "disabling the default retains existing annotation styles"
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert!(app(&mut h).root_project().theme.is_some());
}
