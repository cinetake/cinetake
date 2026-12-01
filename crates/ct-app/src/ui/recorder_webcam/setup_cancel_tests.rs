//! Actual setup-modal teardown, with no native devices or eligible native source.

use super::*;
use crate::app::EditorApp;
use egui_kittest::{Harness, kittest::Queryable};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
    mpsc,
};

#[path = "setup_cancel_tests/fixture.rs"]
mod fixture;
use fixture::*;

mod modes;
mod replacement;

#[derive(Clone, Copy)]
enum Close {
    Cancel,
    Escape,
}

fn close(h: &mut UiHarness, action: Close) {
    match action {
        Close::Cancel => h
            .get_by_role_and_label(egui::accesskit::Role::Button, &tr("dialog-cancel"))
            .click(),
        Close::Escape => h.key_press(egui::Key::Escape),
    }
    h.run_steps(2);
}

#[test]
fn cancel_setup_with_held_preview_returns_before_the_source_is_released() {
    held_modal_close(Close::Cancel);
}

#[test]
fn escape_setup_with_held_preview_returns_before_the_source_is_released() {
    held_modal_close(Close::Escape);
}

fn held_modal_close(action: Close) {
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
    let mut h = harness(setup);
    h.run_steps(2);
    let project = app(&h).root_project().clone();
    let settings = app(&h).settings.clone();
    assert!(app(&h).state.recorder_dialog.is_some());
    let (returned_tx, returned_rx) = mpsc::channel();
    let (armed_tx, armed_rx) = mpsc::channel();
    let source_drops = drops.clone();
    let controller = std::thread::spawn(move || {
        let _ = armed_tx.send(());
        let responsive = returned_rx.recv_timeout(WATCHDOG).is_ok();
        let early_drops = source_drops.load(Ordering::SeqCst);
        // Also releases on controller unwind; neither baseline nor UI panic can
        // strand the owned generated source.
        drop(release);
        (responsive, early_drops)
    });
    let armed = armed_rx.recv_timeout(CLEANUP_WAIT);
    let driven = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        close(&mut h, action);
        assert!(app(&h).state.recorder_dialog.is_none());
        let _ = returned_tx.send(());
    }));
    drop(returned_tx);
    let controlled = controller.join();
    let ended = released.recv_timeout(CLEANUP_WAIT);

    // Cleanup comes before behavioral assertions for both the failing baseline
    // and unexpected UI/harness failures.
    let opened = opened.expect("generated source entered before modal teardown");
    armed.expect("release controller was armed");
    let (responsive, early_drops) = controlled.expect("release controller");
    let (created_on, dropped_on) = ended.expect("generated source eventually released");
    if let Err(panic) = driven {
        std::panic::resume_unwind(panic);
    }
    assert_eq!(created_on, opened);
    assert_eq!(dropped_on, opened);
    assert_ne!(dropped_on, caller);
    assert_eq!(
        early_drops, 0,
        "the read remained held until the controller released it"
    );
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    // Both the original Stop and the proposed immediate stop request happen
    // synchronously inside modal teardown, before UI return/release. After the
    // source has ended there can be no racing read: a second entry proves that
    // teardown detached without actually requesting Stop.
    assert!(
        continued.try_recv().is_err(),
        "closed setup must stop before another source read"
    );
    assert!(responsive, "setup close waited on the held preview source");
    assert_unchanged(&h, &project, &settings);
    h.run_steps(2);
    assert!(app(&h).state.recorder_dialog.is_none());
    assert_unchanged(&h, &project, &settings);
}

#[test]
fn setup_without_a_preview_closes_without_starting_or_changing_the_project() {
    for action in [Close::Cancel, Close::Escape] {
        let mut h = harness(no_devices());
        h.run_steps(2);
        let project = app(&h).root_project().clone();
        let settings = app(&h).settings.clone();
        close(&mut h, action);
        assert!(app(&h).state.recorder_dialog.is_none());
        assert_unchanged(&h, &project, &settings);
    }
}

#[test]
fn dropping_setup_after_take_camera_keeps_the_handed_source_alive() {
    let caller = std::thread::current().id();
    let Held {
        mut setup,
        entered,
        continued,
        released,
        drops,
        mut release,
    } = held_preview();
    let opened = entered.recv_timeout(CLEANUP_WAIT);
    let camera = setup
        .take_camera()
        .expect("the generated camera is running");
    assert!(setup.preview.is_none());
    assert!(setup.preview_for.is_none());
    drop(setup);
    release.first();
    // A subsequent source call proves setup destruction did not stop the camera
    // that was taken. No exact number of racing background reads is asserted.
    let still_running = continued.recv_timeout(CLEANUP_WAIT);
    camera.stop_without_waiting();
    drop(release);
    let ended = released.recv_timeout(CLEANUP_WAIT);
    let opened = opened.expect("generated source entered");
    let (created_on, dropped_on) = ended.expect("handed camera eventually released");
    assert_eq!(created_on, opened);
    assert_eq!(dropped_on, opened);
    assert_ne!(dropped_on, caller);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    still_running.expect("handed source kept running after setup was dropped");
}
