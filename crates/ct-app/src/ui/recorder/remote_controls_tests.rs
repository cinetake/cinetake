//! Remote visibility is a persisted UI choice; Close uses the ordinary Stop path.
use super::*;
use crate::settings::{RecordingDefaults, Settings};
use egui_kittest::{Harness, kittest::Queryable};

mod native;

fn settings() -> Settings {
    let mut settings = Settings::default();
    for target in [
        Target::RecorderPause,
        Target::RecorderStop,
        Target::RecorderMarker,
    ] {
        settings.shortcuts.set(target, None).unwrap();
    }
    settings
}

fn recording_settings(output: PathBuf) -> RecordingSettings {
    RecordingSettings {
        source: CaptureSource::Monitor(1),
        fps: 30,
        microphone: None,
        system_audio: false,
        keystrokes: false,
        hardware_encoding: false,
        webcam: None,
        output,
    }
}

fn input(close: bool) -> egui::RawInput {
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            vec2(1440.0, 900.0),
        )),
        ..Default::default()
    };
    if close {
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .events
            .push(egui::ViewportEvent::Close);
    }
    input
}

#[test]
fn remote_visibility_loads_old_settings_and_round_trips_both_choices() {
    let old: Settings = serde_json::from_str(r#"{"recording":{"countdown":false}}"#).unwrap();
    assert!(!old.recording.remote_visible);
    assert!(!old.recording.countdown);
    for remote_visible in [true, false] {
        let mut settings = old.clone();
        settings.recording.remote_visible = remote_visible;
        let decoded: Settings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(decoded, settings);
    }
}

#[test]
fn setup_checkbox_reaches_start_and_persists_for_the_next_dialog() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("settings.json");
    let mut app_settings = settings();
    app_settings.language = Some(ct_i18n::Language::German);
    app_settings.paths.media_cache = Some(directory.path().join("cache"));
    let defaults = RecordingDefaults {
        microphone: false,
        system_audio: false,
        ..Default::default()
    };
    let mut setup = Some(RecorderDialog::from_devices(
        &defaults,
        vec![MonitorInfo {
            index: 1,
            device: "fixture".into(),
            name: "Fixture".into(),
            width: 1920,
            height: 1080,
            origin: [0, 0],
        }],
        Vec::new(),
        Vec::new(),
        WebcamSetup::from_devices(&defaults, Vec::new()),
    ));
    let mut h = Harness::builder()
        .with_size(vec2(1280.0, 720.0))
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            egui_kittest::wgpu::create_render_state(
                egui_kittest::wgpu::default_wgpu_setup(),
                Default::default(),
            ),
        ))
        .build_ui_state(
            |ui, app: &mut Option<EditorApp>| {
                let app = app.get_or_insert_with(|| {
                    let mut app = EditorApp::new_without_playback(
                        ui.ctx(),
                        app_settings.clone(),
                        Some(path.clone()),
                        None,
                    );
                    app.recording_recovery = None;
                    app.recording_checkpoint_dir = None;
                    app.state.recorder_dialog = setup.take();
                    app
                });
                show_dialog(ui.ctx(), app);
            },
            None,
        );
    h.run();
    h.get_by_label(&tr("recorder-remote-visible")).click();
    h.run();
    h.get_by_label(&tr("recorder-remote-visible-help"));
    for label in [
        tr("recorder-remote-visible"),
        tr("recorder-remote-visible-help"),
        format!("{}  {}", icon::RECORD, tr("recorder-start")),
    ] {
        assert!(
            h.ctx
                .viewport_rect()
                .contains_rect(h.get_by_label(&label).rect()),
            "remote recording controls must fit: {label}"
        );
    }
    let screenshots = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-screens");
    std::fs::create_dir_all(&screenshots).unwrap();
    h.render()
        .unwrap()
        .save(screenshots.join("recorder-remote-visible-de.png"))
        .unwrap();
    h.get_by_label(&format!("{}  {}", icon::RECORD, tr("recorder-start")))
        .click();
    h.run();
    let app = h.state().as_ref().unwrap();
    assert!(matches!(
        app.recording.as_ref().map(|session| &session.phase),
        Some(Phase::Countdown { .. })
    ));
    let saved = Settings::load_from(&path).unwrap();
    assert!(saved.recording.remote_visible);
    assert!(
        RecorderDialog::from_devices(
            &saved.recording,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            WebcamSetup::from_devices(&saved.recording, Vec::new())
        )
        .remote_visible
    );
    assert!(!app.doc.is_dirty());
}

#[test]
fn close_cancels_even_an_expired_countdown_before_opening_sources() {
    for expired in [false, true] {
        let ctx = Context::default();
        let mut app = EditorApp::new_without_playback(&ctx, settings(), None, None);
        ctx.run_ui(input(false), |ui| {
            begin(
                ui.ctx(),
                &mut app,
                recording_settings("unused.mkv".into()),
                true,
                false,
                || None,
                |_| Ok(()),
            )
            .unwrap()
        })
        .drop_without_applying_deltas();
        let Phase::Countdown { until, starter, .. } = &mut app.recording.as_mut().unwrap().phase
        else {
            unreachable!()
        };
        *until = if expired {
            Instant::now()
        } else {
            Instant::now() + Duration::from_secs(3600)
        };
        *starter = Some(Box::new(|_, _, _| {
            panic!("Close must win over countdown startup")
        }));
        let before = app.root_project().clone();
        let mut passes = 0;
        let output = ctx.run_ui(input(true), |ui| {
            app.show(ui);
            if passes == 0 {
                ui.request_discard("exercise close across repeated UI passes");
            }
            passes += 1;
        });
        let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
        assert!(commands.contains(&ViewportCommand::CancelClose));
        assert!(!commands.contains(&ViewportCommand::Close));
        assert!(app.recording.is_none());
        assert_eq!(app.root_project(), &before);
        assert!(!app.doc.is_dirty());
        output.drop_without_applying_deltas();
    }
}

#[test]
fn minimized_close_cancels_without_needing_a_ui_pass() {
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, settings(), None, None);
    ctx.run_ui(input(false), |ui| {
        begin(
            ui.ctx(),
            &mut app,
            recording_settings("unused.mkv".into()),
            true,
            false,
            || None,
            |_| Ok(()),
        )
        .unwrap()
    })
    .drop_without_applying_deltas();
    let mut raw = input(true);
    raw.viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .minimized = Some(true);
    let mut frame = eframe::Frame::_new_kittest();
    let output = ctx.run_logic(&raw, |ctx| {
        <EditorApp as eframe::App>::logic(&mut app, ctx, &mut frame)
    });
    let commands = &output.viewport_commands[&egui::ViewportId::ROOT];
    assert!(commands.contains(&ViewportCommand::CancelClose));
    assert!(commands.contains(&ViewportCommand::Minimized(false)));
    assert!(commands.contains(&ViewportCommand::Focus));
    assert!(!commands.contains(&ViewportCommand::Close));
    assert!(app.recording.is_none());
    assert!(!app.doc.is_dirty());
}
