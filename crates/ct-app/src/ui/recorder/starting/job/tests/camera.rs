//! Actual startup Job custody of a live generated preview; no native acquisition.

use super::*;
use std::thread::ThreadId;

use crate::ui::recorder::preview_fixture::{Camera, RETURN_WATCHDOG, WAIT};

fn preview_matches(camera: &Webcam, pixels: &Arc<Vec<u8>>) -> bool {
    camera
        .latest()
        .is_some_and(|frame| Arc::ptr_eq(&frame.bgra, pixels))
}

fn with_camera(camera: &mut Camera) -> Input {
    let mut input = input();
    input.camera = camera.camera.take();
    input
}

fn failed_spawn(job: &mut Job, ctx: &egui::Context) {
    job.start_using(ctx, |_| {
        Err(std::io::Error::other("generated spawn failure"))
    });
}

#[test]
fn failed_spawn_keeps_the_same_live_preview_for_one_retry() {
    let mut camera = Camera::new();
    let held = camera.held.recv_timeout(WAIT);
    let pixels = camera.pixels.clone();
    let calls = Arc::new(AtomicUsize::new(0));
    let invoked = calls.clone();
    let (seen_tx, seen_rx) = mpsc::channel();
    let mut job = Job::new(
        with_camera(&mut camera),
        Box::new(move |_, preview, registry| {
            invoked.fetch_add(1, Ordering::SeqCst);
            let same = preview
                .as_ref()
                .is_some_and(|preview| preview_matches(preview, &pixels));
            let _ = seen_tx.send((same, registry.is_none(), std::thread::current().id()));
            drop(preview);
            Err(RecorderError::NoFrames)
        }),
    );
    let ctx = egui::Context::default();
    failed_spawn(&mut job, &ctx);
    failed_spawn(&mut job, &ctx);
    let retained = job.work.lock().unwrap().as_ref().is_some_and(|work| {
        work.input
            .camera
            .as_ref()
            .is_some_and(|preview| preview_matches(preview, &camera.pixels))
    });
    let calls_before_retry = calls.load(Ordering::SeqCst);
    let drops_before_retry = camera.drops.load(Ordering::SeqCst);
    let pending_before_retry = job.poll().is_none();
    let reported_spawn_error = job.spawn_error.is_some();
    job.start(&ctx);
    job.start(&ctx);
    let seen = seen_rx.recv_timeout(WAIT);
    camera.release();
    let completion = finish(&mut job);
    let worker = held.expect("preview is live and its next read is held");
    camera.assert_released_once(worker);
    let (same, no_registry, startup_worker) = seen.expect("retry reaches starter");
    assert!(retained && pending_before_retry && reported_spawn_error);
    assert_eq!((calls_before_retry, drops_before_retry), (0, 0));
    assert!(
        same && no_registry,
        "retry passes the original live preview"
    );
    assert_ne!(startup_worker, std::thread::current().id());
    assert_ne!(
        startup_worker, worker,
        "startup does not replace the camera owner"
    );
    assert!(matches!(
        completion,
        Completion::Failed(RecorderError::NoFrames)
    ));
    job.start(&ctx);
    assert!(job.poll().is_none());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn cancel_after_failed_spawn_retries_camera_cleanup_without_calling_starter() {
    let mut camera = Camera::new();
    let held = camera.held.recv_timeout(WAIT);
    let calls = Arc::new(AtomicUsize::new(0));
    let invoked = calls.clone();
    let mut job = Job::new(
        with_camera(&mut camera),
        Box::new(move |_, _, _| {
            invoked.fetch_add(1, Ordering::SeqCst);
            panic!("cancelled startup must not call its opener");
        }),
    );
    let ctx = egui::Context::default();
    failed_spawn(&mut job, &ctx);
    job.cancel();
    job.cancel();
    let retained_before_retry = job.work.lock().unwrap().as_ref().is_some_and(|work| {
        work.input
            .camera
            .as_ref()
            .is_some_and(|preview| preview_matches(preview, &camera.pixels))
    });
    let drops_before_retry = camera.drops.load(Ordering::SeqCst);
    let (started_tx, started_rx) = mpsc::channel::<ThreadId>();
    job.start_using(&ctx, move |work| {
        Ok(std::thread::spawn(move || {
            let _ = started_tx.send(std::thread::current().id());
            work();
        }))
    });
    let startup_worker = started_rx.recv_timeout(WAIT);
    camera.release();
    let completion = finish(&mut job);
    let worker = held.expect("preview read held before cancellation");
    camera.assert_released_once(worker);
    assert!(retained_before_retry);
    assert_eq!(drops_before_retry, 0);
    assert_ne!(
        startup_worker.expect("cleanup worker starts"),
        std::thread::current().id()
    );
    assert!(matches!(completion, Completion::Cancelled(Ok(()))));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(job.cancelling && job.work.lock().unwrap().is_none());
    assert!(job.poll().is_none());
}

#[test]
fn owner_loss_after_failed_spawn_does_not_wait_for_the_held_camera_driver() {
    let mut camera = Camera::new();
    let held = camera.held.recv_timeout(WAIT);
    let calls = Arc::new(AtomicUsize::new(0));
    let invoked = calls.clone();
    let mut job = Job::new(
        with_camera(&mut camera),
        Box::new(move |_, _, _| {
            invoked.fetch_add(1, Ordering::SeqCst);
            Err(RecorderError::NoFrames)
        }),
    );
    failed_spawn(&mut job, &egui::Context::default());
    let release = camera.release.take();
    let before_release = camera.drops.clone();
    let (returned_tx, returned_rx) = mpsc::channel();
    let (armed_tx, armed_rx) = mpsc::channel();
    let controller = std::thread::spawn(move || {
        let _ = armed_tx.send(());
        let returned = returned_rx.recv_timeout(RETURN_WATCHDOG).is_ok();
        let drops = before_release.load(Ordering::SeqCst);
        drop(release);
        (returned, drops)
    });
    let armed = armed_rx.recv_timeout(WAIT);
    let abandoned = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(job)));
    let _ = returned_tx.send(());
    let controlled = controller.join();
    let worker = held.expect("preview read held before owner loss");
    camera.assert_released_once(worker);
    // Without a stop request, a third read would see the released test channel
    // disconnect and end the source anyway, masking an abandoned live wrapper.
    assert_eq!(
        camera.reads.load(Ordering::SeqCst),
        2,
        "owner loss requests stop after the preview and the held read"
    );
    armed.expect("release controller armed before owner loss");
    let (responsive, drops_before_release) = controlled.expect("release controller joins");
    assert_eq!(drops_before_release, 0);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    if let Err(panic) = abandoned {
        std::panic::resume_unwind(panic);
    }
    assert!(
        responsive,
        "failed-spawn owner Drop must return before driver release"
    );
}

#[test]
fn a_real_starter_panic_keeps_preview_cleanup_on_its_existing_worker() {
    let mut camera = Camera::new();
    let held = camera.held.recv_timeout(WAIT);
    let pixels = camera.pixels.clone();
    let (entered_tx, entered_rx) = mpsc::channel();
    let mut job = Job::new(
        with_camera(&mut camera),
        Box::new(move |_, preview, _| {
            let same = preview
                .as_ref()
                .is_some_and(|preview| preview_matches(preview, &pixels));
            let _ = entered_tx.send((same, std::thread::current().id()));
            panic!("generated starter panic with an owned preview");
        }),
    );
    job.start(&egui::Context::default());
    let entered = entered_rx.recv_timeout(WAIT);
    camera.release();
    let completion = finish(&mut job);
    let worker = held.expect("preview read held before starter panic");
    camera.assert_released_once(worker);
    let (same, startup_worker) = entered.expect("real worker reaches panicking starter");
    assert!(same);
    assert_ne!(startup_worker, std::thread::current().id());
    assert!(matches!(completion, Completion::WorkerFailed));
    assert!(job.poll().is_none());
}
