//! Actual mode/device selection with generated sources and explicit ownership barriers.

use super::*;

mod pending;
use pending::Pending;
mod support;
use support::{
    Factory, Opened, TestUi, assert_quiet, choose, display, open_combo, opening, stale_picture,
};

#[derive(Clone, Copy)]
enum Change {
    Mode,
    Device,
}

#[test]
fn selecting_a_resolution_replaces_the_held_preview_without_waiting() {
    change_preview(Change::Mode);
}

#[test]
fn selecting_devices_keeps_only_the_latest_preview_and_transfers_its_ownership() {
    change_preview(Change::Device);
}

fn change_preview(change: Change) {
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
    let (mut h, factory) = display(setup);
    h.run_steps(2);
    assert_quiet(&factory, 0);
    stale_picture(&mut h);
    let (selected, expected) = match change {
        Change::Mode => {
            open_combo(&mut h, &tr("recorder-webcam-automatic"));
            (
                tr("recorder-webcam-default"),
                WebcamSettings {
                    device: "generated-A".to_owned(),
                    resolution: CameraResolution::Default,
                },
            )
        }
        Change::Device => {
            open_combo(&mut h, "Generated A");
            (
                "Generated B".to_owned(),
                WebcamSettings {
                    device: "generated-B".to_owned(),
                    resolution: CameraResolution::Automatic,
                },
            )
        }
    };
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
        choose(&mut h, &selected);
        opening(&h, &expected);
        let _ = returned_tx.send(());
    }));
    drop(returned_tx);
    let controlled = controller.join();
    let ended = released.recv_timeout(CLEANUP_WAIT);
    let opened = opened.expect("old generated source entered its held read");
    armed.expect("controller armed before the actual selection click");
    let (responsive, early_drops) = controlled.expect("controller joined");
    let (created_on, dropped_on) = ended.expect("old source ended after release");
    if let Err(panic) = driven {
        std::panic::resume_unwind(panic);
    }
    assert_eq!((created_on, dropped_on), (opened, opened));
    assert_ne!(dropped_on, caller);
    assert_eq!(early_drops, 0);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    assert!(
        continued.try_recv().is_err(),
        "replaced source continued without Stop"
    );
    assert!(
        responsive,
        "selection waited on the old source in the UI thread"
    );

    let first = factory
        .requests
        .recv_timeout(CLEANUP_WAIT)
        .expect("one selected opener");
    assert_eq!(first.wanted, expected);
    assert_quiet(&factory, 1);
    let (latest, count) = match change {
        Change::Mode => (first, 1),
        Change::Device => (replace_pending_device(&mut h, &factory, first), 2),
    };
    finish_current(h, factory, latest, count);
}

fn replace_pending_device(h: &mut TestUi, factory: &Factory, mut obsolete: Opened) -> Opened {
    let opened = obsolete
        .pending
        .entered
        .recv_timeout(CLEANUP_WAIT)
        .expect("B factory is actually held before the next selection");
    assert_eq!(obsolete.pending.reads.load(Ordering::SeqCst), 0);
    stale_picture(h);
    open_combo(h, "Generated B");
    choose(h, "Generated C");
    let next = factory
        .requests
        .recv_timeout(CLEANUP_WAIT)
        .expect("latest C opener");
    assert_eq!(
        next.wanted,
        WebcamSettings {
            device: "generated-C".to_owned(),
            resolution: CameraResolution::Automatic,
        }
    );
    opening(h, &next.wanted);
    assert_quiet(factory, 2);
    assert_eq!(obsolete.pending.drops.load(Ordering::SeqCst), 0);
    // B has already entered its synthetic factory. This is not a native gate:
    // release it after C owns the slot, then prove Stop prevents its first read.
    obsolete.pending.release_open();
    let ended = obsolete
        .pending
        .dropped
        .recv_timeout(CLEANUP_WAIT)
        .expect("the superseded admitted factory must eventually clean up");
    obsolete.pending.finish_release();
    assert_eq!(ended, (opened, opened));
    assert_eq!(obsolete.pending.drops.load(Ordering::SeqCst), 1);
    assert_eq!(obsolete.pending.reads.load(Ordering::SeqCst), 0);
    h.run_steps(2);
    opening(h, &next.wanted);
    assert_quiet(factory, 2);
    next
}

fn finish_current(mut h: TestUi, factory: Factory, mut latest: Opened, count: usize) {
    let opened = latest
        .pending
        .entered
        .recv_timeout(CLEANUP_WAIT)
        .expect("latest generated factory entered");
    latest.pending.release_open();
    // The second source read starts only after its first frame reached latest().
    latest
        .pending
        .held
        .recv_timeout(CLEANUP_WAIT)
        .expect("latest picture published");
    h.run_steps(2);
    let frame = h.state().preview.as_ref().unwrap().latest().unwrap();
    assert!(Arc::ptr_eq(&frame.bgra, &latest.pending.pixels));
    assert_eq!(h.state().shown, frame.sequence);
    let texture = h
        .state()
        .texture
        .as_ref()
        .expect("current preview texture")
        .id();
    let tuple = h.state().preview_for.clone();
    h.run_steps(4);
    assert_eq!(h.state().settings().as_ref(), Some(&latest.wanted));
    assert_eq!(h.state().preview_for, tuple);
    assert_eq!(h.state().shown, frame.sequence);
    assert_eq!(h.state().texture.as_ref().unwrap().id(), texture);
    assert_quiet(&factory, count);

    let camera = h
        .state_mut()
        .take_camera()
        .expect("latest preview transferred");
    assert!(h.state().preview.is_none() && h.state().preview_for.is_none());
    drop(h);
    latest.pending.release_read();
    let continued = latest.pending.continued.recv_timeout(CLEANUP_WAIT);
    camera.stop_without_waiting();
    latest.pending.finish_release();
    let ended = latest
        .pending
        .dropped
        .recv_timeout(CLEANUP_WAIT)
        .expect("transferred source eventually released");
    assert_eq!(ended, (opened, opened));
    assert_eq!(latest.pending.drops.load(Ordering::SeqCst), 1);
    assert_eq!(factory.calls.load(Ordering::SeqCst), count);
    continued.expect("setup Drop did not stop the transferred latest camera");
}
