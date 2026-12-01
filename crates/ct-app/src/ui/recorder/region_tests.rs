use super::*;
use egui_kittest::{Harness, kittest::Queryable};

fn setup(monitors: Vec<MonitorInfo>) -> RecorderDialog {
    let defaults = crate::settings::RecordingDefaults {
        source: crate::settings::RecordingSource::Region,
        ..Default::default()
    };
    RecorderDialog::from_devices(
        &defaults,
        monitors,
        Vec::new(),
        Vec::new(),
        WebcamSetup::from_devices(&defaults, Vec::new()),
    )
}

#[test]
fn region_setup_offers_an_accessible_drag_selector_on_the_selected_monitor() {
    let mut dialog = Some(setup(vec![MonitorInfo {
        index: 2,
        device: r"\\.\DISPLAY2".into(),
        name: "Test display".into(),
        width: 1920,
        height: 1080,
        origin: [-1920, 120],
    }]));
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .build_ui_state(
            move |ui, state: &mut Option<EditorApp>| {
                let app = state.get_or_insert_with(|| {
                    let settings = crate::settings::Settings {
                        language: Some(ct_i18n::Language::English),
                        ..Default::default()
                    };
                    let mut app = EditorApp::new(ui.ctx(), settings, None, None);
                    app.state.recorder_dialog = dialog.take();
                    app
                });
                show_dialog(ui.ctx(), app);
            },
            None,
        );
    harness.run();
    harness
        .get_by_role_and_label(
            egui::accesskit::Role::Button,
            &ct_i18n::tr("recorder-region-select"),
        )
        .click();
    harness.run();
    let app = harness.state().as_ref().unwrap();
    assert!(!app.doc.editor.can_undo(), "setup is not a project edit");
    assert!(!app.doc.is_dirty());
}

#[test]
fn region_presets_fit_displays_with_odd_physical_dimensions() {
    let mut dialog = setup(vec![MonitorInfo {
        index: 2,
        device: r"\\.\DISPLAY2".into(),
        name: "Odd display".into(),
        width: 1919,
        height: 1079,
        origin: [-1919, 0],
    }]);
    dialog.region_preset = 0;
    dialog.apply_preset();
    assert_eq!(dialog.region, [0, 0, 1918, 1078]);
    assert!(dialog.settings(PathBuf::new()).is_some());
}
