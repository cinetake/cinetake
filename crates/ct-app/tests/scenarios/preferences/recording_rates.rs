use super::*;
use ct_app::preferences::Devices;
use ct_i18n::tr;
use egui::accesskit::Toggled;

fn open_recording_preferences(h: &mut Harness<'static, Option<EditorApp>>) {
    // Cancel/Apply discards the catalog, but remembers the last tab. Supply an empty catalog
    // before opening preferences again so a retained recording tab never starts discovery.
    app(h).state.preferences.devices = Some(Devices::default());
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_idle();
    let label = Action::Preferences.label();
    h.event(egui::Event::Text(label.clone()));
    h.run_idle();
    super::super::palette_canvas_media::palette_row(h, &label).click();
    h.run_idle();
    assert!(app(h).state.show_preferences);
    h.get_by_role_and_label(Role::Button, &tr("prefs-recording"))
        .click();
    h.run_idle();
    assert_eq!(app(h).state.preferences.tab, 1);
}

fn rate_is_selected(h: &Harness<'static, Option<EditorApp>>, rate: u32) {
    for fps in [15, 24, 30, 60, 120] {
        let label = fps.to_string();
        let button = h.get_by_role_and_label(Role::Button, &label);
        assert!(!button.accesskit_node().is_disabled());
        let expected = if rate == fps {
            Toggled::True
        } else {
            Toggled::False
        };
        assert_eq!(button.accesskit_node().toggled(), Some(expected), "{fps}");
    }
}

fn assert_high_rate_help(h: &Harness<'static, Option<EditorApp>>, expected: bool) {
    let label = tr("recorder-fps-output-help");
    let help = h.query_by_label(&label);
    assert_eq!(help.is_some(), expected, "output fps help: {label}");
    if let Some(help) = help {
        assert!(h.ctx.content_rect().contains_rect(help.rect()), "{label}");
    }
}

#[cfg(windows)]
fn check_setup(h: &mut Harness<'static, Option<EditorApp>>, suffix: &str) {
    use ct_app::ui::{recorder::RecorderDialog, recorder_webcam::WebcamSetup};
    // An empty monitor/window/microphone/camera catalog makes starting impossible.
    let saved = app(h).settings.recording.clone();
    app(h).state.recorder_dialog = Some(RecorderDialog::from_devices(
        &saved,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        WebcamSetup::from_devices(&saved, Vec::new()),
    ));
    h.run_idle();
    rate_is_selected(h, 120);
    for fps in [15, 24, 30, 60, 120] {
        h.get_by_role_and_label(Role::Button, &fps.to_string())
            .click();
        h.run_idle();
        rate_is_selected(h, fps);
    }
    assert_high_rate_help(h, true);
    screenshot(h, &format!("phase13-r2-record-setup-{suffix}"));
    h.get_by_role_and_label(Role::Button, &tr("dialog-cancel"))
        .click();
    h.run_idle();
    assert!(app(h).state.recorder_dialog.is_none());
}

#[test]
fn localized_120_selection_applies_only_the_output_fps_and_cancel_keeps_saved_bytes() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        let project_path = directory.path().join("fixture.ctproj");
        let mut original = Settings {
            language: Some(language),
            ..Default::default()
        };
        original.paths.recordings = Some(directory.path().join("recordings"));
        original.paths.media_cache = Some(directory.path().join("cache"));
        original.recording.fps = 24;
        original.recording.microphone = false;
        original.recording.camera = false;
        original.recording.system_audio = false;
        original.recording.hardware = false;
        original.recording.keystrokes = true;
        original.save_to(&path).unwrap();
        let mut h = persistent_harness(original.clone(), path.clone());
        h.run_idle();
        let editor = app(&mut h);
        editor
            .edit("Generated history", |project| {
                project.settings.background = [19, 49, 89, 255];
                Ok(())
            })
            .unwrap();
        editor.doc.save_as(&project_path).unwrap();
        let project = editor.root_project().clone();
        let undo = editor.doc.editor.undo_id();
        let revision = editor.doc.editor.revision();
        assert!(editor.doc.editor.can_undo());
        let project_bytes = std::fs::read(&project_path).unwrap();
        let settings_bytes = std::fs::read(&path).unwrap();

        open_recording_preferences(&mut h);
        rate_is_selected(&h, 24);
        assert_high_rate_help(&h, false);
        h.get_by_role_and_label(Role::Button, "120").focus();
        h.run_idle();
        h.key_press(Key::Space);
        h.run_idle();
        rate_is_selected(&h, 120);
        assert_eq!(
            app(&mut h)
                .state
                .preferences
                .draft
                .as_ref()
                .unwrap()
                .recording
                .fps,
            120
        );
        assert_high_rate_help(&h, true);
        screenshot(&mut h, &format!("phase13-r2-record-preferences-{suffix}"));
        assert_eq!(app(&mut h).settings, original);
        assert_eq!(std::fs::read(&path).unwrap(), settings_bytes);
        h.get_by_role_and_label(Role::Button, &tr("prefs-apply"))
            .click();
        run_until(&mut h, |app| !app.state.preferences.is_busy());
        h.run_idle();
        let mut expected = original;
        expected.recording.fps = 120;
        assert!(!app(&mut h).state.show_preferences);
        assert_eq!(app(&mut h).settings, expected);
        assert_eq!(Settings::load_from(&path).as_ref(), Some(&expected));
        let saved = std::fs::read(&path).unwrap();

        open_recording_preferences(&mut h);
        rate_is_selected(&h, 120);
        h.get_by_role_and_label(Role::Button, "15").click();
        h.run_idle();
        rate_is_selected(&h, 15);
        assert_high_rate_help(&h, false);
        h.get_by_role_and_label(Role::Button, &tr("dialog-cancel"))
            .click();
        h.run_idle();
        #[cfg(windows)]
        check_setup(&mut h, suffix);
        assert_eq!(std::fs::read(&path).unwrap(), saved);
        assert_eq!(std::fs::read(&project_path).unwrap(), project_bytes);
        let editor = app(&mut h);
        assert_eq!(editor.settings, expected);
        assert_eq!(editor.root_project(), &project);
        assert_eq!(editor.doc.editor.undo_id(), undo);
        assert_eq!(editor.doc.editor.revision(), revision);
        assert!(!editor.doc.is_dirty());
    }
    ct_i18n::set_language(Language::English);
}
