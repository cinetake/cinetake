//! Real setup-row replacement with generated sources and a forbidden native opener.

use super::*;

const DEVICE: &str = "generated-preview-replacement";

fn eligible(mut setup: WebcamSetup) -> WebcamSetup {
    assert!(setup.preview.is_some());
    setup.cameras = vec![CameraDevice {
        id: DEVICE.to_owned(),
        name: "Generated preview".to_owned(),
    }];
    setup.enabled = true;
    setup.device = Some(DEVICE.to_owned());
    setup.resolution = CameraResolution::Automatic;
    setup.preview_for = Some((DEVICE.to_owned(), CameraResolution::Automatic));
    setup
}

fn display(setup: WebcamSetup, opens: Arc<AtomicUsize>) -> Harness<'static, WebcamSetup> {
    ct_i18n::set_language(ct_i18n::Language::English);
    Harness::builder()
        .with_size(vec2(540.0, 300.0))
        .build_ui_state(
            move |ui, setup: &mut WebcamSetup| {
                setup.show_with_opener(ui, &mut |_, _| {
                    opens.fetch_add(1, Ordering::SeqCst);
                    panic!("this generated UI test must never open a device");
                });
            },
            setup,
        )
}

#[test]
fn disabling_the_preview_returns_before_its_source_is_released() {
    let caller = std::thread::current().id();
    let Held {
        setup,
        entered,
        continued,
        released,
        drops,
        release,
    } = held_preview();
    let opened = entered.recv_timeout(CLEANUP_WAIT);
    let opens = Arc::new(AtomicUsize::new(0));
    let mut h = display(eligible(setup), opens.clone());
    h.run_steps(2);
    let expected = h
        .state()
        .settings()
        .expect("the generated choice is enabled");
    // A visible old thumbnail must also be cleared when the camera is disabled.
    let texture = h.ctx.load_texture(
        "generated-held-preview",
        ColorImage::from_rgba_unmultiplied([2, 2], &[255; 16]),
        TextureOptions::LINEAR,
    );
    h.state_mut().texture = Some(texture);
    h.state_mut().shown = 99;

    let (returned_tx, returned_rx) = mpsc::channel();
    let (armed_tx, armed_rx) = mpsc::channel();
    let source_drops = drops.clone();
    let controller = std::thread::spawn(move || {
        let _ = armed_tx.send(());
        let responsive = returned_rx.recv_timeout(WATCHDOG).is_ok();
        let early_drops = source_drops.load(Ordering::SeqCst);
        drop(release);
        (responsive, early_drops)
    });
    let armed = armed_rx.recv_timeout(CLEANUP_WAIT);
    let driven = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        h.get_by_role_and_label(
            egui::accesskit::Role::CheckBox,
            &format!("{}  {}", icon::WEBCAM, tr("recorder-webcam")),
        )
        .click();
        h.run_steps(2);
        let setup = h.state();
        assert!(!setup.enabled);
        assert!(setup.settings().is_none());
        assert!(setup.preview.is_none());
        assert!(setup.preview_for.is_none());
        assert!(setup.texture.is_none());
        assert_eq!(setup.shown, 0);
        assert_eq!(setup.device.as_deref(), Some(expected.device.as_str()));
        assert_eq!(setup.resolution, expected.resolution);
        let _ = returned_tx.send(());
    }));
    drop(returned_tx);
    let controlled = controller.join();
    let ended = released.recv_timeout(CLEANUP_WAIT);

    // Complete cleanup before diagnosing either baseline behavior or harness errors.
    let opened = opened.expect("source entered its held read before the UI action");
    armed.expect("release controller armed");
    let (responsive, early_drops) = controlled.expect("release controller joined");
    let (created_on, dropped_on) = ended.expect("the owned source eventually ended");
    if let Err(panic) = driven {
        std::panic::resume_unwind(panic);
    }
    assert_eq!(created_on, opened);
    assert_eq!(dropped_on, opened);
    assert_ne!(dropped_on, caller);
    assert_eq!(early_drops, 0);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    // Stop is requested synchronously before UI return, so the held read must
    // not be followed by another read once the controller permits it to finish.
    assert!(
        continued.try_recv().is_err(),
        "disable detached without Stop"
    );
    assert_eq!(opens.load(Ordering::SeqCst), 0);
    assert!(
        responsive,
        "disabling waited for the held source on the UI thread"
    );
    h.run_steps(2);
    assert!(h.state().preview.is_none() && h.state().settings().is_none());
    assert_eq!(opens.load(Ordering::SeqCst), 0);
}

#[test]
fn unchanged_selection_keeps_the_preview_without_opening_or_stopping_it() {
    let caller = std::thread::current().id();
    let Held {
        setup,
        entered,
        continued,
        released,
        drops,
        mut release,
    } = held_preview();
    let opened = entered.recv_timeout(CLEANUP_WAIT);
    let opens = Arc::new(AtomicUsize::new(0));
    let mut h = display(eligible(setup), opens.clone());
    let settings = h.state().settings();
    let preview_for = h.state().preview_for.clone();
    h.run_steps(4);
    assert_eq!(h.state().settings(), settings);
    assert_eq!(h.state().preview_for, preview_for);
    assert!(h.state().preview.is_some());
    assert_eq!(opens.load(Ordering::SeqCst), 0);
    assert_eq!(drops.load(Ordering::SeqCst), 0);

    // No extra UI frame after take_camera: custody now belongs to the consumer.
    let camera = h
        .state_mut()
        .take_camera()
        .expect("the original preview remained owned");
    drop(h);
    release.first();
    let still_running = continued.recv_timeout(CLEANUP_WAIT);
    camera.stop_without_waiting();
    drop(release);
    let ended = released.recv_timeout(CLEANUP_WAIT);
    let opened = opened.expect("the generated source entered");
    let (created_on, dropped_on) = ended.expect("the handed source eventually ended");
    assert_eq!(created_on, opened);
    assert_eq!(dropped_on, opened);
    assert_ne!(dropped_on, caller);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    assert_eq!(opens.load(Ordering::SeqCst), 0);
    still_running.expect("unchanged selection and setup Drop did not stop the taken preview");
}
