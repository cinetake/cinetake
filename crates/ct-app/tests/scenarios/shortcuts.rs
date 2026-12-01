use super::*;

pub fn flow() {
    use ct_app::shortcuts::{Binding, Platform, Target};
    use egui::accesskit::Role;
    let mut h = harness(Language::English, ThemeChoice::Dark);
    settle(&mut h);
    app(&mut h).state.run(Action::Preferences);
    settle(&mut h);
    h.get_by_label("Keyboard shortcuts").click();
    settle(&mut h);
    search(&mut h, "Redo");
    h.get_by_label("Change shortcut for Redo").click();
    settle(&mut h);
    assert_eq!(
        app(&mut h).state.shortcuts.capture,
        Some(Target::Action(Action::Redo)),
        "Change must enter capture"
    );
    h.key_press_modifiers(Modifiers::COMMAND, Key::F7);
    settle(&mut h);
    assert_eq!(
        app(&mut h)
            .settings
            .shortcuts
            .primary(Action::Redo)
            .unwrap()
            .logical_key,
        Key::F7
    );
    let saved = serde_json::to_string(&app(&mut h).settings).unwrap();
    assert_eq!(
        serde_json::from_str::<Settings>(&saved).unwrap(),
        app(&mut h).settings
    );
    h.get_by_label("Clear shortcut for Redo").click();
    settle(&mut h);
    assert!(
        app(&mut h)
            .settings
            .shortcuts
            .primary(Action::Redo)
            .is_none()
    );
    h.get_by_label("Reset shortcut for Redo").click();
    settle(&mut h);
    assert_eq!(
        app(&mut h)
            .settings
            .shortcuts
            .bindings(Target::Action(Action::Redo))
            .len(),
        2
    );

    search(&mut h, "Split");
    h.get_by_label("Change shortcut for Split at Playhead")
        .click();
    settle(&mut h);
    let before = app(&mut h).settings.shortcuts.clone();
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    settle(&mut h);
    assert_eq!(
        app(&mut h).settings.shortcuts,
        before,
        "a default alias conflict is atomic"
    );
    assert!(app(&mut h).state.shortcuts.error.is_some());
    h.get_by_label("Change shortcut for Split at Playhead")
        .click();
    settle(&mut h);
    h.key_press(Key::Escape);
    settle(&mut h);
    assert!(
        app(&mut h).state.shortcuts.open,
        "Escape cancels capture, keeping the editor open"
    );

    search(&mut h, "Recording:");
    h.get_by_label("Change shortcut for Recording: Pause or resume")
        .click();
    settle(&mut h);
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::F8);
    settle(&mut h);
    assert_eq!(
        app(&mut h)
            .settings
            .shortcuts
            .bindings(Target::RecorderPause)[0],
        Binding::from_event(
            Key::F8,
            Modifiers::COMMAND | Modifiers::SHIFT,
            Platform::current()
        )
    );
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        app(&mut h).state.shortcuts.search.clear();
        settle(&mut h);
        screenshot(&mut h, &format!("phase10c-shortcuts-{suffix}"));
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    settle(&mut h);
    h.get_by_label("Reset all shortcuts").click();
    settle(&mut h);
    assert!(app(&mut h).settings.shortcuts.is_default());

    search(&mut h, "Properties");
    let target = Target::Action(Action::ToggleProperties);
    h.get_by_label(&format!("Change shortcut for {}", target.label()))
        .click();
    settle(&mut h);
    h.key_press_modifiers(Modifiers::COMMAND, Key::F7);
    settle(&mut h);
    h.get_by_label("Back to preferences").click();
    settle(&mut h);
    // Shortcut edits are immediate; cancelling the preferences draft preserves them.
    let shortcuts = app(&mut h).settings.shortcuts.clone();
    h.get_by_label("Cancel").click();
    settle(&mut h);
    assert_eq!(app(&mut h).settings.shortcuts, shortcuts);
    assert!(!app(&mut h).state.show_preferences);
    let before = app(&mut h).settings.show_properties;
    h.key_press_modifiers(Modifiers::COMMAND, Key::F7);
    settle(&mut h);
    assert_eq!(
        app(&mut h).settings.show_properties,
        !before,
        "dispatch uses the edited keymap"
    );
    h.key_press_modifiers(Modifiers::COMMAND, Key::Num2);
    settle(&mut h);
    assert_eq!(
        app(&mut h).settings.show_properties,
        !before,
        "old shortcut no longer dispatches"
    );

    // A customized otherwise-global action must leave text input and AltGr alone.
    app(&mut h)
        .add_annotation(
            ct_model::Annotation::text("Shortcut typing"),
            None,
            ct_model::Time::ZERO,
        )
        .unwrap();
    settle(&mut h);
    for (modifiers, key) in [
        (Modifiers::SHIFT, Key::S),
        (Modifiers::COMMAND | Modifiers::ALT, Key::F8),
    ] {
        let binding = Binding::from_event(key, modifiers, Platform::current());
        app(&mut h)
            .settings
            .shortcuts
            .set(target, Some(binding))
            .unwrap();
        h.get_by_role(Role::MultilineTextInput).focus();
        h.step();
        h.key_press_modifiers(modifiers, key);
        settle(&mut h);
        assert!(
            app(&mut h).settings.show_properties,
            "typing modifiers do not dispatch a custom application action"
        );
    }
}

fn search(h: &mut Harness<'static, Option<EditorApp>>, text: &str) {
    use egui::accesskit::Role;
    let field = h.get_by_role_and_label(Role::TextInput, "Find a command");
    field.focus();
    h.step();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.step();
    h.get_by_role_and_label(Role::TextInput, "Find a command")
        .type_text(text);
    settle(h);
    assert_eq!(app(h).state.shortcuts.search, text);
}

// Centered dialogs measure their bounds over two passes after filtering or status changes.
fn settle(h: &mut Harness<'static, Option<EditorApp>>) {
    h.run_steps(2);
    h.run_idle();
}
