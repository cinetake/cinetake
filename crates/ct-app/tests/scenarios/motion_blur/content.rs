//! Actual content opt-in control, shared palette commands, history, lock and save.
use super::*;
use ct_i18n::Language;

fn includes(h: &mut Harness<'static, Option<EditorApp>>, id: ct_model::ClipId) -> bool {
    app(h)
        .project()
        .timeline
        .clip(id)
        .unwrap()
        .effects
        .motion_blur
        .unwrap()
        .include_content
}

fn checkbox_label() -> String {
    ct_i18n::tr("fx-motion-include-content")
}

fn click_content(h: &mut Harness<'static, Option<EditorApp>>) {
    let label = checkbox_label();
    h.get_by_role_and_label(Role::CheckBox, &label)
        .scroll_to_me();
    h.run_idle();
    assert!(
        !h.get_by_role_and_label(Role::CheckBox, &label)
            .accesskit_node()
            .is_disabled()
    );
    h.get_by_role_and_label(Role::CheckBox, &label).click();
    h.run_idle();
}

fn add_blur(h: &mut Harness<'static, Option<EditorApp>>) {
    click_label(h, &ct_i18n::tr("visual-fx-motion-blur"));
}

pub fn flow() {
    let (mut h, id) = fixture(Language::English);
    add_blur(&mut h);
    let added = app(&mut h).root_project().clone();
    assert!(!includes(&mut h, id));
    let ctx = h.ctx.clone();
    let command = |stable: &str| {
        ct_app::palette_commands::all()
            .into_iter()
            .find(|command| command.stable_id() == stable)
            .unwrap()
    };
    let include = command("visual.motion-blur.content.include");
    let exclude = command("visual.motion-blur.content.exclude");
    assert!(include.enabled(app(&mut h)));
    assert!(!exclude.enabled(app(&mut h)));

    click_content(&mut h);
    let enabled = app(&mut h).root_project().clone();
    let mut expected = added.clone();
    mutable_clip(&mut expected, id)
        .effects
        .motion_blur
        .as_mut()
        .unwrap()
        .include_content = true;
    assert_eq!(
        enabled, expected,
        "checkbox changes only the existing boolean"
    );
    assert!(!include.enabled(app(&mut h)));
    assert!(exclude.enabled(app(&mut h)));
    let undo = app(&mut h).doc.editor.undo_id();
    include.execute(app(&mut h), &ctx);
    h.run_idle();
    assert_eq!(
        app(&mut h).doc.editor.undo_id(),
        undo,
        "equal disabled palette choice is inert"
    );
    assert_history(&mut h, Action::Undo, &added);
    assert_history(&mut h, Action::Redo, &enabled);

    set_ms(&mut h, 37.125);
    assert!(
        includes(&mut h, id),
        "duration must preserve the content opt-in"
    );
    let exposure_changed = app(&mut h).root_project().clone();
    exclude.execute(app(&mut h), &ctx);
    h.run_idle();
    assert!(!includes(&mut h, id));
    assert_history(&mut h, Action::Undo, &exposure_changed);
    assert_history(&mut h, Action::Undo, &enabled);
    assert_history(&mut h, Action::Redo, &exposure_changed);

    // Locked tracks disable both the checkbox and the palette commands.
    app(&mut h)
        .edit_root("Generated lock", |project| {
            let at = project.timeline.find(id).unwrap();
            project.timeline.tracks[at.track].locked = true;
            Ok(())
        })
        .unwrap();
    h.run_idle();
    assert!(
        h.get_by_role_and_label(Role::CheckBox, &checkbox_label())
            .accesskit_node()
            .is_disabled()
    );
    let locked = app(&mut h).root_project().clone();
    assert!(!include.enabled(app(&mut h)) && !exclude.enabled(app(&mut h)));
    exclude.execute(app(&mut h), &ctx);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &locked);
    assert_history(&mut h, Action::Undo, &exposure_changed);

    // The rendered frame succeeds and the format records the option.
    ct_engine::export::render_frame(
        app(&mut h).root_project(),
        Time::from_seconds(2.0),
        [160, 90],
        None,
    )
    .expect("content exposure renders the generated clip");
    h.render().expect("generated content opt-in frame");
    screenshot(&mut h, "phase13-motion-content-option-en");
    let directory = tempfile::tempdir().unwrap();
    let saved = directory.path().join("motion-content.ctproj");
    app(&mut h).doc.save_as(&saved).unwrap();
    let json = std::fs::read_to_string(&saved).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&json).unwrap()["version"],
        51
    );
    let reopened = ct_app::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &exposure_changed);
    app(&mut h).doc = reopened;
    app(&mut h).state.selection = vec![id];
    h.run_idle();
    assert!(includes(&mut h, id));
    assert!(
        !h.get_by_role_and_label(Role::CheckBox, &checkbox_label())
            .accesskit_node()
            .is_disabled()
    );
    drop(h);

    // The translated control in the other core languages.
    for (language, name) in [(Language::German, "de"), (Language::Russian, "ru")] {
        let (mut h, id) = fixture(language);
        add_blur(&mut h);
        click_content(&mut h);
        assert!(includes(&mut h, id));
        screenshot(&mut h, &format!("phase13-motion-content-option-{name}"));
    }
    ct_i18n::set_language(Language::English);
}
