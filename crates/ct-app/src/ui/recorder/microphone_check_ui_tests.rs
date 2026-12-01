//! Real setup controls with generated levels and an injected microphone opener.
use super::*;
use egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

struct Meter {
    drops: Arc<AtomicUsize>,
}

impl microphone_check::Meter for Meter {
    fn take_peak(&mut self) -> f32 {
        0.5
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::SeqCst);
    }
}

type UiHarness = Harness<'static, Option<EditorApp>>;

fn until(h: &mut UiHarness, predicate: impl Fn(&EditorApp) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        h.run_steps(1);
        if predicate(h.state().as_ref().unwrap()) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "generated meter reaches its state"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn click(h: &mut UiHarness, key: &str) {
    h.get_by_role_and_label(Role::Button, &tr(key)).click();
    h.run_steps(2);
}

#[test]
fn microphone_test_controls_start_stop_switch_and_report_failure_without_editing() {
    // The app sets the process-wide language from its settings; a parallel test
    // switching it would change the labels this test looks up.
    if crate::isolated_ui_test::run() {
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("settings.json");
    let settings = crate::settings::Settings {
        language: Some(ct_i18n::Language::English),
        ..Default::default()
    };
    settings.save_to(&path).unwrap();
    let original = std::fs::read(&path).unwrap();
    let defaults = crate::settings::RecordingDefaults {
        microphone: true,
        microphone_name: Some("Generated A".into()),
        camera: false,
        system_audio: false,
        hardware: false,
        ..Default::default()
    };
    let opened = Arc::new(Mutex::new(Vec::new()));
    let drops = Arc::new(AtomicUsize::new(0));
    let work_opened = opened.clone();
    let work_drops = drops.clone();
    let mut setup = RecorderDialog::from_devices(
        &defaults,
        vec![MonitorInfo {
            index: 0,
            device: "generated".into(),
            name: "Generated display".into(),
            width: 1920,
            height: 1080,
            origin: [0, 0],
        }],
        Vec::new(),
        vec![
            "Generated A".into(),
            "Generated B".into(),
            "Generated failure".into(),
        ],
        WebcamSetup::from_devices(&defaults, Vec::new()),
    );
    setup.microphone_check = microphone_check::Controller::with_opener(move |name| {
        work_opened.lock().unwrap().push(name.clone());
        if name.as_deref() == Some("Generated failure") {
            return Err("Generated microphone failure".into());
        }
        Ok(Box::new(Meter {
            drops: work_drops.clone(),
        }))
    });
    let mut setup = Some(setup);
    let stored_settings = settings.clone();
    let saved_path = path.clone();
    let mut h = Harness::builder()
        .with_size(vec2(1280.0, 900.0))
        .build_ui_state(
            move |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| {
                    let mut app = EditorApp::new_without_playback(
                        ui.ctx(),
                        stored_settings.clone(),
                        Some(saved_path.clone()),
                        None,
                    );
                    app.state.recorder_dialog = setup.take();
                    app
                });
                show_dialog(ui.ctx(), app);
            },
            None,
        );
    h.run_steps(3);
    let project = h.state().as_ref().unwrap().root_project().clone();
    assert!(
        opened.lock().unwrap().is_empty(),
        "setup opens no microphone"
    );
    click(&mut h, "recorder-mic-test-start");
    until(&mut h, |app| {
        app.state
            .recorder_dialog
            .as_ref()
            .unwrap()
            .microphone_check
            .level()
            == 0.5
    });
    h.get_by_label(&ct_i18n::tr!("recorder-mic-test-level", db = "-6"));
    let recording = format!("{}  {}", icon::RECORD, tr("recorder-start"));
    assert!(
        h.get_by_role_and_label(Role::Button, &recording)
            .accesskit_node()
            .is_disabled()
    );

    h.get_by_role_and_label(Role::ComboBox, &tr("recorder-mic"))
        .click();
    h.run_steps(2);
    h.get_by_label("Generated B").click();
    until(&mut h, |app| {
        !app.state
            .recorder_dialog
            .as_ref()
            .unwrap()
            .microphone_check
            .is_busy()
    });
    assert_eq!(*opened.lock().unwrap(), [Some("Generated A".into())]);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    assert!(
        !h.get_by_role_and_label(Role::Button, &recording)
            .accesskit_node()
            .is_disabled()
    );

    click(&mut h, "recorder-mic-test-start");
    until(&mut h, |app| {
        app.state
            .recorder_dialog
            .as_ref()
            .unwrap()
            .microphone_check
            .level()
            == 0.5
    });
    click(&mut h, "recorder-mic-test-stop");
    until(&mut h, |app| {
        !app.state
            .recorder_dialog
            .as_ref()
            .unwrap()
            .microphone_check
            .is_busy()
    });
    assert_eq!(drops.load(Ordering::SeqCst), 2);

    h.get_by_role_and_label(Role::ComboBox, &tr("recorder-mic"))
        .click();
    h.run_steps(2);
    h.get_by_label("Generated failure").click();
    h.run_steps(2);
    click(&mut h, "recorder-mic-test-start");
    until(&mut h, |app| {
        app.state
            .recorder_dialog
            .as_ref()
            .unwrap()
            .microphone_check
            .error()
            .is_some()
            && !app
                .state
                .recorder_dialog
                .as_ref()
                .unwrap()
                .microphone_check
                .is_busy()
    });
    h.get_by_label(&ct_i18n::tr!(
        "recorder-mic-test-error",
        details = "Generated microphone failure"
    ));
    h.get_by_role_and_label(Role::ComboBox, &tr("recorder-mic"))
        .click();
    h.run_steps(2);
    h.get_by_label("Generated B").click();
    h.run_steps(2);
    click(&mut h, "recorder-mic-test-start");
    until(&mut h, |app| {
        app.state
            .recorder_dialog
            .as_ref()
            .unwrap()
            .microphone_check
            .level()
            == 0.5
    });
    click(&mut h, "dialog-cancel");
    until(&mut h, |_| drops.load(Ordering::SeqCst) == 3);
    let app = h.state().as_ref().unwrap();
    assert!(app.state.recorder_dialog.is_none() && app.recording.is_none());
    assert_eq!(app.root_project(), &project);
    assert!(!app.doc.is_dirty() && !app.doc.editor.can_undo());
    assert_eq!(app.settings, settings);
    assert_eq!(std::fs::read(&path).unwrap(), original);
    assert_eq!(opened.lock().unwrap().len(), 4);
}
