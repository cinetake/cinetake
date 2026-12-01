use super::*;

pub fn flow() {
    use ct_model::{Annotation, Time};
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    let id = app(&mut h)
        .add_annotation(Annotation::text("Searchable commands"), Some(0), Time::ZERO)
        .unwrap();
    h.run_idle();
    let before = app(&mut h).project().clone();
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    app(&mut h).state.palette.as_mut().unwrap().query = "Behaviors: Pop · Entry".into();
    h.run_idle();
    // Enter applies the drawer's behavior command as a single history item.
    h.key_press(Key::Enter);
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
    assert_eq!(app(&mut h).project(), &before);
    let ctx = h.ctx.clone();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        h.key_press_modifiers(Modifiers::COMMAND, Key::K);
        h.run_idle();
        app(&mut h).state.palette.as_mut().unwrap().query = ct_i18n::tr("tool-visual-fx");
        h.run_idle();
        screenshot(&mut h, &format!("phase10c-palette-{suffix}"));
        h.key_press(Key::Escape);
        h.run_idle();
    }
}
