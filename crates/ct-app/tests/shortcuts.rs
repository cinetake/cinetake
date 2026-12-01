//! Portable shortcut settings and conflict handling do not depend on a native window.

use ct_app::actions::Action;
use ct_app::settings::Settings;
use ct_app::shortcuts::{Binding, Platform, ShortcutSettings, Target};
use egui::{Key, KeyboardShortcut, Modifiers};

fn chord(key: Key) -> Binding {
    Binding::from_shortcut(KeyboardShortcut::new(Modifiers::COMMAND, key))
}

#[test]
fn recording_markers_have_a_configurable_global_binding_with_conflicts() {
    let mut settings = ShortcutSettings::default();
    let target = Target::RecorderMarker;
    assert_eq!(target.stable_id(), "recording.marker");
    assert_eq!(settings.bindings(target), vec![chord(Key::F8)]);
    assert!(Target::all().contains(&target));
    let before = settings.clone();
    assert!(
        settings
            .set(Target::RecorderPause, Some(chord(Key::F8)))
            .is_err()
    );
    assert_eq!(settings, before);
    settings.set(target, Some(chord(Key::F6))).unwrap();
    assert_eq!(settings.bindings(target), vec![chord(Key::F6)]);
    let saved = serde_json::to_string(&settings).unwrap();
    assert_eq!(
        serde_json::from_str::<ShortcutSettings>(&saved).unwrap(),
        settings
    );
    settings.set(target, None).unwrap();
    assert!(settings.bindings(target).is_empty());
    settings.reset(target);
    assert!(settings.is_default());
}

#[test]
fn the_new_marker_default_preserves_legacy_explicit_chords_without_rewriting_settings() {
    for (json, target) in [
        (
            r#"{"overrides":{"undo":{"key":"F8","primary":true}}}"#,
            Target::Action(Action::Undo),
        ),
        (
            r#"{"overrides":{"recording.pause":{"key":"F8","primary":true}}}"#,
            Target::RecorderPause,
        ),
    ] {
        let mut settings: ShortcutSettings = serde_json::from_str(json).unwrap();
        let before = settings.clone();
        assert_eq!(settings.bindings(target), vec![chord(Key::F8)]);
        assert!(settings.bindings(Target::RecorderMarker).is_empty());
        if target == Target::Action(Action::Undo) {
            assert_eq!(settings.primary(Action::Undo), chord(Key::F8).shortcut());
        }
        assert_eq!(
            settings, before,
            "effective defaults do not rewrite saved overrides"
        );
        assert!(
            settings
                .set(Target::RecorderMarker, Some(chord(Key::F8)))
                .is_err()
        );
        assert!(settings.reset_checked(Target::RecorderMarker).is_err());
        assert_eq!(settings, before);
        settings.reset(target);
        assert_eq!(
            settings.bindings(Target::RecorderMarker),
            vec![chord(Key::F8)]
        );
    }
    let unknown: ShortcutSettings =
        serde_json::from_str(r#"{"overrides":{"future.command":{"key":"F8","primary":true}}}"#)
            .unwrap();
    assert_eq!(
        unknown.bindings(Target::RecorderMarker),
        vec![chord(Key::F8)]
    );
}

#[test]
fn defaults_are_omitted_and_every_action_has_a_stable_unique_id() {
    let settings = Settings::default();
    assert!(
        !serde_json::to_string(&settings)
            .unwrap()
            .contains("\"shortcuts\"")
    );
    let legacy: Settings = serde_json::from_str("{}").unwrap();
    assert_eq!(legacy.shortcuts, ShortcutSettings::default());
    let ids: std::collections::HashSet<_> = Action::ALL.iter().map(|a| a.stable_id()).collect();
    assert_eq!(ids.len(), Action::ALL.len());
    assert_eq!(Action::SaveProject.stable_id(), "save_project");
    assert_eq!(
        settings
            .shortcuts
            .primary(Action::Redo)
            .unwrap()
            .logical_key,
        Key::Y
    );
}

#[test]
fn overrides_roundtrip_and_replace_default_aliases() {
    let mut settings = Settings::default();
    settings
        .shortcuts
        .set(Target::Action(Action::Redo), Some(chord(Key::F7)))
        .unwrap();
    assert_eq!(
        settings.shortcuts.bindings(Target::Action(Action::Redo)),
        vec![chord(Key::F7)]
    );
    let json = serde_json::to_string(&settings).unwrap();
    assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), settings);
    settings
        .shortcuts
        .set(Target::Action(Action::Redo), None)
        .unwrap();
    assert!(settings.shortcuts.primary(Action::Redo).is_none());
    settings.shortcuts.reset(Target::Action(Action::Redo));
    assert_eq!(
        settings
            .shortcuts
            .bindings(Target::Action(Action::Redo))
            .len(),
        2
    );
    assert!(settings.shortcuts.is_default());
}

#[test]
fn conflicts_include_default_aliases_and_recorder_globals_without_mutation() {
    let mut shortcuts = ShortcutSettings::default();
    let before = shortcuts.clone();
    let alternate = Binding::from_shortcut(KeyboardShortcut::new(
        Modifiers::COMMAND.plus(Modifiers::SHIFT),
        Key::Z,
    ));
    assert!(
        shortcuts
            .set(Target::Action(Action::Split), Some(alternate))
            .is_err()
    );
    assert_eq!(shortcuts, before);
    let f9 = Binding::from_shortcut(KeyboardShortcut::new(Modifiers::NONE, Key::F9));
    assert!(
        shortcuts
            .set(Target::Action(Action::Split), Some(f9))
            .is_err()
    );
    assert_eq!(shortcuts, before);
    shortcuts
        .set(Target::RecorderPause, Some(chord(Key::F7)))
        .unwrap();
    assert!(
        shortcuts
            .set(Target::RecorderStop, Some(chord(Key::F7)))
            .is_err()
    );
}

#[test]
fn primary_modifier_tracks_platform_and_mac_control_stays_distinct() {
    let portable = chord(Key::K);
    let windows = portable.for_platform(Platform::Other).unwrap();
    assert!(windows.modifiers.ctrl && windows.modifiers.command);
    assert!(!windows.modifiers.mac_cmd);
    let mac = portable.for_platform(Platform::Mac).unwrap();
    assert!(mac.modifiers.mac_cmd && mac.modifiers.command);
    assert!(!mac.modifiers.ctrl);
    let physical = Binding::from_event(Key::K, Modifiers::CTRL, Platform::Mac);
    let mac = physical.for_platform(Platform::Mac).unwrap();
    assert!(mac.modifiers.ctrl && !mac.modifiers.command && !mac.modifiers.mac_cmd);
    assert_eq!(
        Binding::from_event(
            Key::K,
            Modifiers::CTRL.plus(Modifiers::COMMAND),
            Platform::Other
        ),
        portable
    );
    assert_eq!(portable.shortcut().unwrap().modifiers, Modifiers::COMMAND);
    assert!(Modifiers::COMMAND.matches_logically(portable.shortcut().unwrap().modifiers));
    assert!(
        (Modifiers::COMMAND | Modifiers::CTRL)
            .matches_logically(portable.shortcut().unwrap().modifiers)
    );
}

#[test]
fn invalid_or_unknown_saved_bindings_leave_defaults_available() {
    let settings:Settings=serde_json::from_str(r#"{"shortcuts":{"overrides":{"save_project":{"key":"unknown"},"future_command":{"key":"F8"}}}}"#).unwrap();
    assert_eq!(
        settings.shortcuts.primary(Action::SaveProject),
        ShortcutSettings::default().primary(Action::SaveProject)
    );
}

#[test]
fn effective_table_keeps_specific_chords_first_and_disabled_commands_out() {
    let mut settings = ShortcutSettings::default();
    settings.set(Target::Action(Action::Undo), None).unwrap();
    let table = settings.table();
    assert!(!table.iter().any(|(_, action)| *action == Action::Undo));
    let at = |action| table.iter().position(|(_, a)| *a == action).unwrap();
    assert!(at(Action::SaveProjectAs) < at(Action::SaveProject));
}

#[test]
fn reset_checks_all_default_aliases_atomically() {
    let redo = Target::Action(Action::Redo);
    let mut settings = ShortcutSettings::default();
    settings.set(redo, None).unwrap();
    let alternate = Binding::from_shortcut(KeyboardShortcut::new(
        Modifiers::COMMAND.plus(Modifiers::SHIFT),
        Key::Z,
    ));
    settings
        .set(Target::Action(Action::Split), Some(alternate))
        .unwrap();
    let before = settings.clone();
    assert!(settings.reset_checked(redo).is_err());
    assert_eq!(settings, before);
    assert!(settings.set(redo, Some(chord(Key::Y))).is_err());
    assert_eq!(settings, before);
}

#[test]
fn custom_actions_cannot_take_text_input_editing_or_altgr_chords() {
    use ct_app::shortcuts::available_while_typing;
    for (modifiers, key) in [
        (Modifiers::NONE, Key::S),
        (Modifiers::SHIFT, Key::S),
        (Modifiers::ALT, Key::S),
        (Modifiers::COMMAND, Key::A),
        (Modifiers::COMMAND, Key::Z),
        (Modifiers::COMMAND, Key::ArrowLeft),
        (Modifiers::COMMAND | Modifiers::ALT, Key::Q),
    ] {
        assert!(!available_while_typing(KeyboardShortcut::new(
            modifiers, key
        )));
    }
    assert!(available_while_typing(KeyboardShortcut::new(
        Modifiers::COMMAND,
        Key::S
    )));
}
