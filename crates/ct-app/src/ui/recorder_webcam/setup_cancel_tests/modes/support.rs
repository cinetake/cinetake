//! UI-only factory routing; this fixture deliberately does not reproduce the device gate.

use super::*;
use egui_kittest::kittest::By;

pub(super) type TestUi = Harness<'static, WebcamSetup>;

pub(super) struct Opened {
    pub wanted: WebcamSettings,
    pub pending: Pending,
}

pub(super) struct Factory {
    pub requests: mpsc::Receiver<Opened>,
    pub calls: Arc<AtomicUsize>,
}

pub(super) fn display(mut setup: WebcamSetup) -> (TestUi, Factory) {
    ct_i18n::set_language(ct_i18n::Language::English);
    setup.cameras = ["A", "B", "C"]
        .map(|tag| CameraDevice {
            id: format!("generated-{tag}"),
            name: format!("Generated {tag}"),
        })
        .to_vec();
    setup.enabled = true;
    setup.device = Some("generated-A".to_owned());
    setup.resolution = CameraResolution::Automatic;
    setup.preview_for = Some(("generated-A".to_owned(), CameraResolution::Automatic));
    assert!(setup.preview.is_some());
    let (send, requests) = mpsc::channel();
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let ui = Harness::builder()
        .with_size(vec2(560.0, 400.0))
        .build_ui_state(
            move |ui, setup: &mut WebcamSetup| {
                setup.show_with_opener(ui, &mut |device, resolution| {
                    // Even an accidental repeated refresh creates only a bounded
                    // number of generated workers and can never call native Open.
                    assert!(counter.fetch_add(1, Ordering::SeqCst) < 4);
                    let (camera, pending) = Pending::new();
                    assert!(
                        send.send(Opened {
                            wanted: WebcamSettings {
                                device: device.to_owned(),
                                resolution
                            },
                            pending,
                        })
                        .is_ok()
                    );
                    camera
                });
            },
            setup,
        );
    (ui, Factory { requests, calls })
}

pub(super) fn open_combo(h: &mut TestUi, value: &str) {
    h.get(By::new().role(egui::accesskit::Role::ComboBox).value(value))
        .click();
    h.run_steps(2);
}

pub(super) fn choose(h: &mut TestUi, label: &str) {
    h.get_by_role_and_label(egui::accesskit::Role::Button, label)
        .click();
    h.run_steps(2);
}

pub(super) fn stale_picture(h: &mut TestUi) {
    let texture = h.ctx.load_texture(
        "generated-stale-mode-picture",
        ColorImage::from_rgba_unmultiplied([2, 2], &[255; 16]),
        TextureOptions::LINEAR,
    );
    h.state_mut().texture = Some(texture);
    h.state_mut().shown = 77;
}

pub(super) fn opening(h: &TestUi, wanted: &WebcamSettings) {
    let setup = h.state();
    assert_eq!(setup.settings().as_ref(), Some(wanted));
    assert_eq!(
        setup.preview_for.as_ref(),
        Some(&(wanted.device.clone(), wanted.resolution))
    );
    assert_eq!(
        setup.preview.as_ref().map(Webcam::state),
        Some(CameraState::Opening)
    );
    assert!(setup.texture.is_none());
    assert_eq!(setup.shown, 0);
}

pub(super) fn assert_quiet(factory: &Factory, expected: usize) {
    assert_eq!(factory.calls.load(Ordering::SeqCst), expected);
    assert!(matches!(
        factory.requests.try_recv(),
        Err(mpsc::TryRecvError::Empty)
    ));
}
