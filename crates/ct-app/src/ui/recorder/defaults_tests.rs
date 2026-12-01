use super::*;
use crate::settings::{CameraSize, RecordingDefaults, RecordingSource};

fn dialog(defaults: &RecordingDefaults) -> RecorderDialog {
    let camera = WebcamSetup::from_devices(
        defaults,
        vec![ct_capture::CameraDevice {
            id: "camera-id".into(),
            name: "Camera".into(),
        }],
    );
    RecorderDialog::from_devices(
        defaults,
        vec![MonitorInfo {
            index: 2,
            device: r"\\.\DISPLAY2".into(),
            name: "Display".into(),
            width: 1920,
            height: 1080,
            origin: [0, 0],
        }],
        vec![WindowInfo {
            handle: 123,
            title: "Window".into(),
            process: "Process".into(),
        }],
        vec!["Microphone".into()],
        camera,
    )
}

#[test]
fn saved_defaults_reach_every_runtime_recording_choice() {
    let defaults = RecordingDefaults {
        source: RecordingSource::Region,
        monitor: Some("Display".into()),
        region: [20, 30, 640, 360],
        fps: 60,
        microphone: true,
        microphone_name: Some("Microphone".into()),
        system_audio: false,
        keystrokes: true,
        countdown: false,
        remote_visible: false,
        hardware: false,
        camera: true,
        camera_id: Some("camera-id".into()),
        camera_size: CameraSize::Size {
            width: 640,
            height: 480,
        },
    };
    let dialog = dialog(&defaults);
    let output = PathBuf::from("chosen-folder/recording.mkv");
    let settings = dialog.settings(output.clone()).unwrap();
    assert!(
        matches!(settings.source,CaptureSource::SelectedRegion(ref selection)
        if selection.rect() == [20,30,640,360] && selection.monitor().id == r"\\.\DISPLAY2")
    );
    assert_eq!(settings.fps, 60);
    assert_eq!(settings.microphone, Some(Some("Microphone".into())));
    assert!(!settings.system_audio);
    assert!(settings.keystrokes);
    assert!(!settings.hardware_encoding);
    assert!(!dialog.countdown);
    assert_eq!(settings.output, output);
    assert_eq!(
        settings.webcam,
        Some(ct_capture::WebcamSettings {
            device: "camera-id".into(),
            resolution: ct_capture::CameraResolution::Size {
                width: 640,
                height: 480
            }
        })
    );
}

#[test]
fn missing_devices_are_visible_and_windows_always_require_fresh_selection() {
    let mut defaults = RecordingDefaults {
        microphone_name: Some("Gone mic".into()),
        camera: true,
        camera_id: Some("Gone camera".into()),
        ..Default::default()
    };
    let missing = dialog(&defaults);
    assert!(missing.saved_microphone_unavailable());
    assert_eq!(missing.microphone.as_deref(), Some("Gone mic"));
    let settings = missing.settings(PathBuf::new()).unwrap();
    assert!(settings.microphone.is_none());
    assert!(settings.webcam.is_none());
    defaults.monitor = Some("Gone display".into());
    assert!(dialog(&defaults).settings(PathBuf::new()).is_none());
    defaults.source = RecordingSource::Window;
    let mut window = dialog(&defaults);
    assert!(window.window.is_none());
    assert!(window.settings(PathBuf::new()).is_none());
    window.window = Some(123);
    assert!(matches!(
        window.settings(PathBuf::new()).unwrap().source,
        CaptureSource::Window(123)
    ));
}

#[test]
fn requesting_a_missing_device_needs_an_explicit_choice() {
    let mut defaults = RecordingDefaults {
        microphone: true,
        microphone_name: Some("Gone mic".into()),
        camera: true,
        camera_id: Some("Gone camera".into()),
        ..Default::default()
    };
    let mut setup = dialog(&defaults);
    setup.use_microphone = true;
    assert!(setup.settings(PathBuf::new()).is_none());
    setup.microphone = Some("Microphone".into());
    let settings = setup.settings(PathBuf::new()).unwrap();
    assert_eq!(settings.microphone, Some(Some("Microphone".into())));
    assert!(!setup.saved_microphone_unavailable());
    assert!(settings.webcam.is_none());
    setup.webcam.enabled = true;
    assert!(setup.settings(PathBuf::new()).is_none());
    setup.webcam.enabled = false;
    assert!(setup.settings(PathBuf::new()).is_some());
    assert_eq!(defaults.microphone_name.as_deref(), Some("Gone mic"));
    assert_eq!(defaults.camera_id.as_deref(), Some("Gone camera"));

    defaults.microphone = false;
    defaults.camera = false;
    assert!(!dialog(&defaults).saved_microphone_unavailable());
}

#[test]
fn saved_region_outside_a_smaller_monitor_cannot_start_until_corrected() {
    let defaults = RecordingDefaults {
        source: RecordingSource::Region,
        monitor: Some("Display".into()),
        region: [1500, 900, 640, 360],
        ..Default::default()
    };
    let mut setup = dialog(&defaults);
    assert_eq!(
        setup.region, defaults.region,
        "the saved intent remains editable"
    );
    assert!(
        setup.settings(PathBuf::new()).is_none(),
        "right and bottom exceed this display"
    );
    setup.region = [1280, 720, 640, 360];
    assert!(
        setup.settings(PathBuf::new()).is_some(),
        "a rectangle ending on the display edge is valid"
    );
    setup.region = [1920, 0, 1, 1];
    assert!(
        setup.settings(PathBuf::new()).is_none(),
        "the origin itself is outside"
    );
    setup.region = [0, 0, 0, 360];
    assert!(
        setup.settings(PathBuf::new()).is_none(),
        "empty regions cannot start"
    );
    setup.region = [u32::MAX, 0, 2, 1];
    assert!(
        setup.settings(PathBuf::new()).is_none(),
        "range checks cannot overflow"
    );
}

#[test]
fn high_rate_saved_setup_does_not_reset_other_preferences() {
    let saved = RecordingDefaults {
        fps: 120,
        microphone: false,
        system_audio: false,
        hardware: false,
        keystrokes: true,
        ..Default::default()
    };
    let settings = dialog(&saved).settings(PathBuf::new()).unwrap();
    assert_eq!(settings.fps, 120);
    assert!(settings.microphone.is_none());
    assert!(!settings.system_audio);
    assert!(!settings.hardware_encoding);
    assert!(settings.keystrokes);
}

#[test]
fn actual_recorder_setup_sends_selected_output_rate_without_starting_a_recorder() {
    use egui_kittest::{Harness, kittest::Queryable};
    let saved = RecordingDefaults {
        camera: false,
        microphone: false,
        system_audio: false,
        hardware: false,
        ..Default::default()
    };
    let directory = tempfile::tempdir().unwrap();
    let checkpoints = directory.path().join("autosave");
    let mut setup = Some(dialog(&saved));
    let mut h = Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .build_ui_state(
            move |ui, app: &mut Option<EditorApp>| {
                let app = app.get_or_insert_with(|| {
                    let mut app =
                        EditorApp::new_without_playback(ui.ctx(), Default::default(), None, None);
                    assert!(app.recording_registry().is_none());
                    app.recording_checkpoint_dir = Some(checkpoints.clone());
                    app.state.recorder_dialog = setup.take();
                    app
                });
                show_dialog(ui.ctx(), app);
            },
            None,
        );
    h.run();
    for fps in [15, 24, 60, 120, 30] {
        h.get_by_label(&fps.to_string()).click();
        h.run();
        let app = h.state().as_ref().unwrap();
        let setup = app.state.recorder_dialog.as_ref().unwrap();
        let requested = setup.settings(PathBuf::new()).unwrap();
        assert_eq!(requested.fps, fps);
        assert!(requested.microphone.is_none() && requested.webcam.is_none());
        assert!(!requested.system_audio);
        assert!(!app.doc.is_dirty() && !app.doc.editor.can_undo());
    }
}

#[test]
fn duplicate_monitor_names_require_identity_and_survive_reordering() {
    let mut base = dialog(&RecordingDefaults::default()).monitors.remove(0);
    base.index = 0; // A missing selection must not alias a catalog index.
    let second = MonitorInfo {
        index: 7,
        device: r"\\.\DISPLAY7".into(),
        ..base.clone()
    };
    let make = |saved: &str, monitors| {
        let defaults = RecordingDefaults {
            monitor: Some(saved.into()),
            ..Default::default()
        };
        RecorderDialog::from_devices(
            &defaults,
            monitors,
            vec![],
            vec![],
            WebcamSetup::from_devices(&defaults, vec![]),
        )
    };
    for monitors in [
        vec![base.clone(), second.clone()],
        vec![second.clone(), base.clone()],
    ] {
        assert_eq!(
            make(&second.device, monitors.clone())
                .monitor_info()
                .unwrap()
                .index,
            7
        );
        assert!(make("Display", monitors.clone()).monitor_info().is_none());
        assert!(make("gone", monitors).monitor_info().is_none());
    }
    assert_eq!(
        make("Display", vec![second.clone()])
            .monitor_info()
            .unwrap()
            .device,
        second.device
    );
    assert_ne!(
        crate::preferences::monitor_label(&base.name, &base.device, true),
        crate::preferences::monitor_label(&second.name, &second.device, true)
    );
}
