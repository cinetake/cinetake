use super::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

fn input() -> Input {
    Input {
        settings: RecordingSettings {
            source: ct_capture::CaptureSource::Monitor(1),
            fps: 30,
            microphone: None,
            system_audio: false,
            keystrokes: false,
            hardware_encoding: false,
            webcam: None,
            output: "unused-start-job.mkv".into(),
        },
        camera: None,
        registry: None,
    }
}

fn finish(job: &mut Job) -> Completion {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(result) = job.poll() {
            let Poll::Finished(result) = result else {
                panic!("generated work has no recorder");
            };
            return result;
        }
        assert!(Instant::now() < deadline, "generated startup must settle");
        std::thread::yield_now();
    }
}

#[test]
fn startup_inputs_are_send_without_native_ui_handles() {
    fn send<T: Send>() {}
    send::<Input>();
    send::<Webcam>();
    send::<RecordingSettings>();
    send::<Registry>();
    send::<Completion>();
    send::<Box<Recorder>>();
}

#[test]
fn failed_spawn_retains_work_for_one_successful_retry() {
    let calls = Arc::new(AtomicUsize::new(0));
    let invoked = calls.clone();
    let mut job = Job::new(
        input(),
        Box::new(move |_, camera, registry| {
            assert!(camera.is_none() && registry.is_none());
            invoked.fetch_add(1, Ordering::SeqCst);
            Err(RecorderError::NoFrames)
        }),
    );
    let ctx = egui::Context::default();
    job.start_using(&ctx, |_| {
        Err(std::io::Error::other("generated spawn failure"))
    });
    assert!(
        job.spawn_error
            .as_ref()
            .unwrap()
            .contains("generated spawn failure")
    );
    assert!(job.work.lock().unwrap().is_some());
    assert!(job.poll().is_none());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    job.start(&ctx);
    job.start(&ctx);
    assert!(matches!(
        finish(&mut job),
        Completion::Failed(RecorderError::NoFrames)
    ));
    job.start(&ctx);
    assert!(job.poll().is_none());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn cancelling_a_failed_spawn_retries_cleanup_without_opening() {
    let mut job = Job::new(
        input(),
        Box::new(|_, _, _| panic!("cancelled work must not open")),
    );
    let ctx = egui::Context::default();
    job.start_using(&ctx, |_| Err(std::io::Error::other("generated failure")));
    job.cancel();
    job.cancel();
    job.start(&ctx);
    assert!(matches!(finish(&mut job), Completion::Cancelled(Ok(()))));
    assert!(job.cancelling);
    assert!(job.work.lock().unwrap().is_none());
}

#[test]
fn worker_panic_becomes_one_terminal_error() {
    let mut job = Job::new(
        input(),
        Box::new(|_, _, _| panic!("generated startup panic")),
    );
    job.start(&egui::Context::default());
    assert!(matches!(finish(&mut job), Completion::WorkerFailed));
    assert!(job.poll().is_none());
}

#[test]
fn cancellation_waits_for_a_held_starter_to_leave_before_completion() {
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let mut job = Job::new(
        input(),
        Box::new(move |_, _, _| {
            let _ = entered_tx.send(());
            let _ = release_rx.recv_timeout(Duration::from_secs(5));
            Err(RecorderError::NoFrames)
        }),
    );
    job.start(&egui::Context::default());
    let entered = entered_rx.recv_timeout(Duration::from_secs(3));
    job.cancel();
    let pending = job.poll().is_none();
    let _ = release_tx.send(());
    let completion = finish(&mut job);
    entered.unwrap();
    assert!(
        pending,
        "cancel must not pretend that native opening has ended"
    );
    assert!(matches!(
        completion,
        Completion::Failed(RecorderError::NoFrames)
    ));
}

#[test]
fn losing_the_ui_owner_during_start_does_not_wait_for_its_worker() {
    let entered = Arc::new(AtomicBool::new(false));
    let work_entered = entered.clone();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (ended_tx, ended_rx) = mpsc::channel();
    let mut job = Job::new(
        input(),
        Box::new(move |_, _, _| {
            work_entered.store(true, Ordering::Release);
            let _ = entered_tx.send(());
            let _ = release_rx.recv_timeout(Duration::from_secs(5));
            let _ = ended_tx.send(());
            Err(RecorderError::NoFrames)
        }),
    );
    let (returned_tx, returned_rx) = mpsc::channel();
    let controller = std::thread::spawn(move || {
        let entered = entered_rx.recv_timeout(Duration::from_secs(3)).is_ok();
        let returned = entered && returned_rx.recv_timeout(Duration::from_secs(2)).is_ok();
        let _ = release_tx.send(());
        returned
    });
    job.start(&egui::Context::default());
    // Taking Work alone does not prove startup began: cancellation may still
    // bypass the starter between that take and its rejection check.
    let deadline = Instant::now() + Duration::from_secs(3);
    while !entered.load(Ordering::Acquire) && Instant::now() < deadline {
        std::thread::yield_now();
    }
    drop(job);
    let _ = returned_tx.send(());
    let returned = controller.join().unwrap();
    ended_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(entered.load(Ordering::Acquire));
    assert!(returned, "UI owner Drop must not join startup");
}

mod camera;
