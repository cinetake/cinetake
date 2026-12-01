use super::*;
use ct_app::settings::PreviewQuality;
use egui::accesskit::Role;

fn persistent_harness(
    settings: Settings,
    path: std::path::PathBuf,
) -> Harness<'static, Option<EditorApp>> {
    let render_state = egui_kittest::wgpu::create_render_state(
        egui_kittest::wgpu::default_wgpu_setup(),
        Default::default(),
    );
    let gpu = render_state.clone();
    Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .with_pixels_per_point(1.0)
        .with_step_dt(FRAME.as_secs_f32())
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            render_state,
        ))
        .build_ui_state(
            move |ui, app: &mut Option<EditorApp>| {
                let app = app.get_or_insert_with(|| {
                    let mut app = EditorApp::new_without_playback(
                        ui.ctx(),
                        settings.clone(),
                        Some(path.clone()),
                        Some(gpu.clone()),
                    );
                    let root = path.parent().expect("temporary settings directory");
                    app.recording_recovery = Some(ct_app::recording_recovery::State::new(
                        ct_capture::recovery::Registry::new(root.join("recovery")),
                    ));
                    app.recording_checkpoint_dir = Some(root.join("checkpoints"));
                    app
                });
                app.show(ui);
            },
            None,
        )
}

pub fn flow() {
    let directory = tempfile::tempdir().unwrap();
    let settings_path = directory.path().join("settings.json");
    let mut settings = Settings {
        language: Some(Language::English),
        ..Default::default()
    };
    settings.paths.recordings = Some(directory.path().join("recordings"));
    settings.paths.media_cache = Some(directory.path().join("cache"));
    settings.save_to(&settings_path).unwrap();
    let original = settings.clone();
    let mut h = persistent_harness(settings, settings_path.clone());
    h.run_idle();
    let project = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Preferences);
    h.run_idle();
    h.get_by_label("Light").click();
    h.run_idle();
    assert_eq!(app(&mut h).settings, original, "theme is a draft");
    h.get_by_label("Cancel").click();
    h.run_idle();
    assert_eq!(Settings::load_from(&settings_path), Some(original.clone()));
    assert_eq!(app(&mut h).settings, original);

    app(&mut h).state.run(Action::Preferences);
    h.run_idle();
    h.get_by_label("Performance").click();
    h.run_idle();
    h.get_by_role_and_label(Role::ComboBox, "Preview resolution")
        .click();
    h.run_idle();
    h.get_by_label("Quarter").click();
    h.run_idle();
    h.get_by_label("Show timeline filmstrips").click();
    h.run_idle();
    h.get_by_label("Create preview proxies for heavy videos after import")
        .click();
    h.run_idle();
    assert!(
        !app(&mut h).settings.performance.auto_preview_proxies,
        "the automatic proxy opt-in is a draft"
    );
    app(&mut h)
        .settings
        .push_recent("opened-while-draft.ctproj".into());
    assert_eq!(
        app(&mut h).settings.performance.preview_quality,
        PreviewQuality::Full
    );
    h.get_by_label("Apply").click();
    run_until(&mut h, |app| !app.state.preferences.is_busy());
    h.run_idle();
    assert!(!app(&mut h).state.show_preferences);
    assert_eq!(
        app(&mut h).settings.performance.preview_quality,
        PreviewQuality::Quarter
    );
    assert!(!app(&mut h).filmstrips.is_enabled());
    assert!(app(&mut h).settings.performance.auto_preview_proxies);
    assert_eq!(
        Settings::load_from(&settings_path).as_ref(),
        Some(&app(&mut h).settings)
    );
    assert_eq!(
        app(&mut h).settings.recent_projects,
        vec![std::path::PathBuf::from("opened-while-draft.ctproj")]
    );
    assert_eq!(app(&mut h).root_project(), &project);
    assert!(!app(&mut h).doc.is_dirty());

    app(&mut h).state.run(Action::Preferences);
    h.run_idle();
    let invalid = directory.path().join("a-file");
    std::fs::write(&invalid, b"keep").unwrap();
    app(&mut h)
        .state
        .preferences
        .draft
        .as_mut()
        .unwrap()
        .paths
        .recordings = Some(invalid);
    let before = app(&mut h).settings.clone();
    h.get_by_label("Apply").click();
    run_until(&mut h, |app| !app.state.preferences.is_busy());
    h.run_idle();
    assert!(app(&mut h).state.preferences.error.is_some());
    assert_eq!(app(&mut h).settings, before);
    assert_eq!(Settings::load_from(&settings_path), Some(before));
    h.key_press(Key::Escape);
    h.run_idle();
    assert!(!app(&mut h).state.show_preferences);

    app(&mut h).state.run(Action::Preferences);
    h.run_idle();
    app(&mut h).state.preferences.devices = Some(ct_app::preferences::Devices {
        monitors: vec![("fixture-id".into(), "Fixture display".into())],
        microphones: vec!["Fixture microphone".into()],
        cameras: vec![("fixture-camera".into(), "Fixture camera".into())],
    });
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        for (tab, name) in [(0, "general"), (1, "recording"), (2, "performance")] {
            app(&mut h).state.preferences.tab = tab;
            h.run_idle();
            screenshot(&mut h, &format!("block2-preferences-{name}-{suffix}"));
        }
    }
    h.key_press(Key::Escape);
    h.run_idle();
    drop(h);
}

#[path = "preferences/recording_rates.rs"]
mod recording_rates;
