//! Stand-in native queries; no input devices, windows or capture are opened.
use super::*;
use std::cell::Cell;

#[path = "window_start_counter_tests.rs"]
mod counter_tests;

fn settings(output: PathBuf) -> RecordingSettings {
    RecordingSettings {
        source: CaptureSource::Window(202),
        fps: 30,
        microphone: None,
        system_audio: false,
        keystrokes: false,
        hardware_encoding: false,
        webcam: None,
        output,
    }
}

fn app(ctx: &Context) -> EditorApp {
    let mut settings = crate::settings::Settings {
        language: Some(ct_i18n::Language::English),
        ..Default::default()
    };
    for target in [
        Target::RecorderPause,
        Target::RecorderStop,
        Target::RecorderMarker,
    ] {
        settings.shortcuts.set(target, None).unwrap();
    }
    EditorApp::new(ctx, settings, None, None)
}

#[test]
fn missing_window_preserves_setup_ownership_and_editor_state() {
    rejected_begin(WindowTargetError::Missing);
}

#[test]
fn minimized_window_preserves_setup_ownership_and_editor_state() {
    rejected_begin(WindowTargetError::Minimized);
}

fn rejected_begin(reason: WindowTargetError) {
    let ctx = Context::default();
    let mut app = app(&ctx);
    app.player.play();
    let before = app.settings.clone();
    let camera_taken = Cell::new(false);
    let mut result = Ok(());
    let mut output = ctx.run_ui(Default::default(), |ui| {
        let ctx = ui.ctx();
        result = super::super::begin(
            ctx,
            &mut app,
            settings(PathBuf::from("unused.mkv")),
            true,
            false,
            || {
                camera_taken.set(true);
                None
            },
            |_| Err(reason),
        );
    });
    output.textures_delta.clear();
    assert_eq!(result, Err(reason));
    assert!(
        !camera_taken.get(),
        "preview ownership must remain with setup"
    );
    assert!(app.recording.is_none());
    assert!(
        app.player.is_playing(),
        "rejected setup must not pause playback"
    );
    assert_eq!(app.settings, before);
    assert!(!app.doc.is_dirty());
    assert!(!app.doc.editor.can_undo());
    let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
    assert!(!commands.iter().any(|command| matches!(
        command,
        ViewportCommand::InnerSize(_)
            | ViewportCommand::Decorations(_)
            | ViewportCommand::WindowLevel(_)
            | ViewportCommand::OuterPosition(_)
    )));
}

#[test]
fn another_ready_instance_retains_its_exact_handle_and_enters_countdown() {
    let ctx = Context::default();
    let mut app = app(&ctx);
    let taken = Cell::new(0);
    let mut output = ctx.run_ui(Default::default(), |ui| {
        let ctx = ui.ctx();
        super::super::begin(
            ctx,
            &mut app,
            settings(PathBuf::from("unused.mkv")),
            true,
            false,
            || {
                taken.set(taken.get() + 1);
                None
            },
            |handle| {
                assert_eq!(handle, 202);
                Ok(())
            },
        )
        .unwrap();
    });
    output.textures_delta.clear();
    let session = app.recording.take().unwrap();
    assert!(matches!(
        session.phase,
        Phase::Countdown {
            settings: RecordingSettings {
                source: CaptureSource::Window(202),
                ..
            },
            ..
        }
    ));
    assert_eq!(taken.get(), 1);
}

#[test]
fn window_minimized_during_countdown_creates_no_registry_or_native_session() {
    rejected_countdown(WindowTargetError::Minimized);
}

#[test]
fn window_closed_during_countdown_creates_no_registry_or_native_session() {
    rejected_countdown(WindowTargetError::Missing);
}

fn rejected_countdown(reason: WindowTargetError) {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("registry");
    let registry = ct_capture::recovery::Registry::new(root.clone());
    let mut camera = None;
    let opened = Cell::new(false);
    let result = after_countdown(
        &settings(directory.path().join("unused.mkv")),
        &mut camera,
        Some(&registry),
        |_| Err(reason),
        |_, _, _| {
            opened.set(true);
            Ok(17)
        },
    );
    assert!(matches!(result, Err(RecorderError::WindowTarget(error)) if error == reason));
    assert!(!opened.get());
    assert!(
        !root.exists(),
        "preflight must precede even recovery registry creation"
    );
}

#[test]
fn window_restored_before_countdown_opens_once_after_current_recheck() {
    let directory = tempfile::tempdir().unwrap();
    let registry = ct_capture::recovery::Registry::new(directory.path().join("registry"));
    let mut camera = None;
    let opened = Cell::new(0);
    let result = after_countdown(
        &settings(directory.path().join("unused.mkv")),
        &mut camera,
        Some(&registry),
        |handle| {
            assert_eq!(handle, 202);
            Ok(())
        },
        |actual, camera, lease| {
            assert_eq!(actual.source, CaptureSource::Window(202));
            assert!(camera.is_none());
            opened.set(opened.get() + 1);
            // Owned test-only lease is explicitly discarded, never offered for recovery.
            lease.discard().unwrap();
            Ok(23)
        },
    );
    assert_eq!(result.unwrap(), 23);
    assert_eq!(opened.get(), 1);
    assert!(registry.discover().unwrap().is_empty());
}

#[test]
fn canceling_failed_setup_preserves_settings_and_creates_no_recording() {
    use egui_kittest::{Harness, kittest::Queryable};
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .build_ui_state(
            |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| {
                    let mut app = app(ui.ctx());
                    let defaults = crate::settings::RecordingDefaults {
                        source: crate::settings::RecordingSource::Window,
                        microphone: false,
                        system_audio: false,
                        camera: false,
                        ..Default::default()
                    };
                    let mut dialog = RecorderDialog::from_devices(
                        &defaults,
                        Vec::new(),
                        vec![WindowInfo {
                            handle: 0,
                            title: "Generated stale window".into(),
                            process: "fixture.exe".into(),
                        }],
                        Vec::new(),
                        WebcamSetup::from_devices(&defaults, Vec::new()),
                    );
                    dialog.window = Some(0);
                    dialog.window_error = Some(WindowTargetError::Missing);
                    app.state.recorder_dialog = Some(dialog);
                    app
                });
                show_dialog(ui.ctx(), app);
            },
            None,
        );
    harness.run();
    let settings = harness.state().as_ref().unwrap().settings.clone();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, &ct_i18n::tr("dialog-cancel"))
        .click();
    harness.run();
    let app = harness.state().as_ref().unwrap();
    assert!(app.state.recorder_dialog.is_none());
    assert!(app.recording.is_none());
    assert_eq!(app.settings, settings);
    assert!(!app.doc.is_dirty());
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn display_setup_never_asks_for_window_state() {
    assert!(
        check_source(&CaptureSource::Monitor(1), |_| panic!(
            "display setup must not inspect an HWND"
        ))
        .is_ok()
    );
}
