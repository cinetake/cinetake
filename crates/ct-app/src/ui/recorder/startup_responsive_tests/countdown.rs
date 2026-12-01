//! Actual pre-deadline Cancel owns cleanup of a live generated camera preview.

use super::*;
use egui_kittest::kittest::Queryable;

#[path = "countdown/ui.rs"]
mod ui;
use super::super::preview_fixture::{Camera, RETURN_WATCHDOG, WAIT};
use ui::Ui;

#[test]
fn countdown_cancel_returns_before_releasing_its_held_preview() {
    cancel_held_preview(true, false);
}

#[test]
fn countdown_cancel_without_an_opener_still_cleans_its_held_preview() {
    cancel_held_preview(false, false);
}

#[test]
fn countdown_close_releases_its_held_preview_in_the_background() {
    cancel_held_preview(true, true);
}

fn cancel_held_preview(has_starter: bool, close: bool) {
    let mut camera = Camera::new();
    let held = camera.held.recv_timeout(WAIT);
    let mut ui = Ui::new(camera.camera.take(), has_starter);
    ui.step();
    ui.step();
    let release = camera.release.take();
    let source_drops = camera.drops.clone();
    let (returned_tx, returned_rx) = mpsc::channel();
    let (armed_tx, armed_rx) = mpsc::channel();
    // This 500-ms watchdog is deliberately shorter than Webcam's existing 1-s
    // Drop wait. It is not a timing-free proof or native device-release guarantee.
    let controller = std::thread::spawn(move || {
        let _ = armed_tx.send(());
        let responsive = returned_rx.recv_timeout(RETURN_WATCHDOG).is_ok();
        let drops_before_release = source_drops.load(Ordering::SeqCst);
        drop(release);
        (responsive, drops_before_release)
    });
    let armed = armed_rx.recv_timeout(WAIT);
    let driven = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if close {
            ui.h.input_mut()
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .events
                .push(egui::ViewportEvent::Close);
        } else {
            ui.h.get_by_role_and_label(egui::accesskit::Role::Button, &tr("dialog-cancel"))
                .click();
        }
        ui.step();
        ui.step();
        let observed = (
            matches!(
                ui.app().recording.as_ref().map(|session| &session.phase),
                Some(Phase::Starting(_))
            ),
            ui.canceling_visible(),
            !ui.has_restored(),
            camera.drops.load(Ordering::SeqCst) == 0,
            ui.unchanged(),
            !ui.app().is_enabled(Action::NewProject)
                && !ui.app().is_enabled(Action::OpenProject)
                && !ui.app().is_enabled(Action::Record),
            ui.calls.load(Ordering::SeqCst),
        );
        // Every actual UI pass has returned before this signal. Capture all held
        // state before notifying the controller, which then releases the source.
        let _ = returned_tx.send(());
        observed
    }));
    drop(returned_tx);
    let controlled = controller.join();
    // Cleanup and controller join precede all behavioral assertions, including RED.
    let worker = held.expect("the preview has an identity frame and a held next read");
    camera.assert_released_once(worker);
    armed.expect("controller armed before driving Cancel");
    let (responsive, drops_before_release) = controlled.expect("release controller joins");
    let observed = match driven {
        Ok(observed) => observed,
        Err(panic) => std::panic::resume_unwind(panic),
    };
    ui.finish_and_assert_one_restore();
    // The UI can return before its cleanup worker sets Stop. A read count here
    // would impose scheduler ordering; exact original-thread release is above.
    assert!(
        responsive,
        "countdown Cancel blocked the actual UI frame until the preview was released"
    );
    assert_eq!(drops_before_release, 0);
    assert_eq!(
        observed,
        (true, true, true, true, true, true, 0),
        "cleanup remains owned while the source is held"
    );
}

#[test]
fn countdown_cancel_without_a_camera_remains_immediate() {
    for has_starter in [true, false] {
        let mut ui = Ui::new(None, has_starter);
        ui.step();
        ui.h.get_by_role_and_label(egui::accesskit::Role::Button, &tr("dialog-cancel"))
            .click();
        ui.step();
        assert!(
            ui.app().recording.is_none(),
            "no blocking owner needs a cleanup job (starter present: {has_starter})"
        );
        ui.finish_and_assert_one_restore();
    }
}

#[test]
fn a_future_countdown_keeps_the_same_preview_until_cancel_is_requested() {
    let mut camera = Camera::new();
    let held = camera.held.recv_timeout(WAIT);
    let mut ui = Ui::new(camera.camera.take(), true);
    let observed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        for _ in 0..4 {
            ui.step();
        }
        let same_preview = ui.app().recording.as_ref().is_some_and(|session| {
            matches!(&session.phase, Phase::Countdown { camera: Some(preview), .. }
                if preview.latest().is_some_and(|frame| Arc::ptr_eq(&frame.bgra, &camera.pixels)))
        });
        (
            same_preview,
            ui.unchanged(),
            ui.has_restored(),
            camera.drops.load(Ordering::SeqCst),
            ui.calls.load(Ordering::SeqCst),
        )
    }));
    // Test-only teardown: stop the retained original wrapper before releasing its
    // generated read. Do not turn this no-Cancel control into a second Cancel test.
    ui.stop_retained_preview();
    camera.release();
    let worker = held.expect("the preview's second read is held");
    camera.assert_released_once(worker);
    let observed = match observed {
        Ok(observed) => observed,
        Err(panic) => std::panic::resume_unwind(panic),
    };
    assert_eq!(observed, (true, true, false, 0, 0));
    assert_eq!(camera.reads.load(Ordering::SeqCst), 2);
}
