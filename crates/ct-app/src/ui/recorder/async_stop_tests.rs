//! Real bar controls and EditorApp::show, with generated work instead of devices.

use super::*;
use crate::{actions::Action, app::Pending as DocumentRequest};
use egui_kittest::{Harness, kittest::Queryable};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

#[path = "adoption_tests.rs"]
mod adoption_tests;

#[path = "completion_tests.rs"]
mod completion_tests;

#[path = "light_retry_tests.rs"]
mod light_retry_tests;

fn session(pending: Pending) -> RecordingSession {
    RecordingSession {
        approved_take: None,
        phase: Phase::Finishing(pending),
        restore: super::super::RestoreInfo {
            hotkeys: None,
            pause_binding: None,
            stop_binding: None,
            marker_binding: None,
            window: None,
            observed_window: None,
            maximized: false,
            hwnd: None,
        },
        levels: (0.0, 0.0),
        discard_armed: None,
        bar_width: 720.0,
        bar_height: super::super::BAR_SIZE[1],
        palette: Default::default(),
        recording_since: None,
        markers: Default::default(),
        drawings: Default::default(),
    }
}

struct Fixture {
    app: Option<EditorApp>,
    session: Option<RecordingSession>,
    entered: Arc<AtomicBool>,
    presented: Option<mpsc::Sender<()>>,
    started: bool,
    directory: std::path::PathBuf,
}

fn harness(fixture: Fixture) -> Harness<'static, Fixture> {
    Harness::builder()
        .with_size(egui::vec2(720.0, 180.0))
        .build_ui_state(
            |ui, data: &mut Fixture| {
                let app = data.app.get_or_insert_with(|| {
                    let mut app = EditorApp::new(
                        ui.ctx(),
                        crate::settings::Settings {
                            language: Some(ct_i18n::Language::English),
                            ..Default::default()
                        },
                        None,
                        None,
                    );
                    app.recording_checkpoint_dir = Some(data.directory.join("autosave"));
                    app.recording_recovery = Some(crate::recording_recovery::State::new(
                        ct_capture::recovery::Registry::new(data.directory.join("registry")),
                    ));
                    app
                });
                if !data.started {
                    let mut action = None;
                    egui::CentralPanel::default().show(ui, |ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            action = super::super::recording_controls(
                                ui,
                                &data.session.as_ref().unwrap().restore,
                                false,
                                None,
                            );
                        });
                    });
                    if action == Some(super::super::BarAction::Stop) {
                        data.started = true;
                        install(ui.ctx(), app, data.session.take().unwrap());
                    }
                } else {
                    app.show(ui);
                    if data.entered.load(Ordering::Acquire)
                        && app.recording.is_some()
                        && let Some(presented) = data.presented.take()
                    {
                        let _ = presented.send(());
                    }
                }
            },
            fixture,
        )
}

#[test]
fn recorder_and_result_are_send_without_moving_the_native_restore_handles() {
    fn send<T: Send>() {}
    send::<Recorder>();
    send::<Completion>();
    send::<ct_capture::recovery::Session>();
}

#[test]
fn stop_control_keeps_the_actual_ui_responsive_and_blocks_document_replacement() {
    let directory = tempfile::tempdir().unwrap();
    let registry = ct_capture::recovery::Registry::new(directory.path().join("registry"));
    let lease = registry
        .begin(&directory.path().join("generated.mkv"))
        .unwrap();
    let files = RecordedFiles {
        video: lease.paths().media.clone(),
        cursor: lease.paths().cursor.clone(),
        webcam: None,
    };
    let entered = Arc::new(AtomicBool::new(false));
    let calls = Arc::new(AtomicUsize::new(0));
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (presented_tx, presented_rx) = mpsc::channel();
    // Always release the stand-in, including against the synchronous baseline.
    // The assertion is a completed UI frame while work is blocked, not a latency guess.
    let controller = std::thread::spawn(move || {
        let began = entered_rx.recv_timeout(Duration::from_secs(2)).is_ok();
        let responsive = began && presented_rx.recv_timeout(Duration::from_secs(2)).is_ok();
        let _ = release_tx.send(());
        responsive
    });
    let work_entered = entered.clone();
    let work_calls = calls.clone();
    let pending = Pending::with_work(
        Operation::Stop,
        files,
        Some(lease),
        Box::new(move || {
            work_calls.fetch_add(1, Ordering::SeqCst);
            work_entered.store(true, Ordering::Release);
            let _ = entered_tx.send(());
            release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            Completion::Stopped(Err(RecorderError::NoFrames))
        }),
    );
    let mut h = harness(Fixture {
        app: None,
        session: Some(session(pending)),
        entered,
        presented: Some(presented_tx),
        started: false,
        directory: directory.path().to_owned(),
    });
    h.run_steps(3);
    h.get_by_role_and_label(
        egui::accesskit::Role::Button,
        &format!("{}  {}", egui_phosphor::regular::STOP, tr("recorder-stop")),
    )
    .click();
    let deadline = Instant::now() + Duration::from_secs(3);
    while h.state().presented.is_some() && Instant::now() < deadline {
        h.run_steps(1);
        std::thread::yield_now();
    }
    let responsive = controller.join().unwrap();
    assert!(
        responsive,
        "Stop blocked the real UI dispatcher until the finalizer was released"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    // The work may already have completed but its result remains owned until polling.
    let app = h.state_mut().app.as_mut().unwrap();
    assert!(app.recording.is_some());
    let before = app.root_project().clone();
    assert!(!app.is_enabled(Action::NewProject));
    assert!(!app.is_enabled(Action::OpenProject));
    assert!(!app.is_enabled(Action::Record));
    app.request(DocumentRequest::NewProject);
    assert_eq!(app.root_project(), &before);
    assert!(
        registry.discover().unwrap().is_empty(),
        "pending result must retain its registry lease"
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        h.run_steps(1);
        let app = h.state().app.as_ref().unwrap();
        if app.recording.is_none()
            && app
                .recording_recovery
                .as_ref()
                .is_none_or(|state| !state.is_busy())
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "finalizer/recovery discovery did not settle"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(h.state().app.as_ref().unwrap().recording.is_none());
    h.run_steps(5);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    drop(h);
    directory.close().unwrap();
}

#[test]
fn ready_job_is_consumed_once() {
    let calls = Arc::new(AtomicUsize::new(0));
    let work_calls = calls.clone();
    let mut job = Job::new(Box::new(move || {
        work_calls.fetch_add(1, Ordering::SeqCst);
        Completion::Discarded(Ok(()))
    }));
    let ctx = egui::Context::default();
    job.start(&ctx);
    job.start(&ctx);
    let deadline = Instant::now() + Duration::from_secs(2);
    while job.poll().is_none() {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert!(job.poll().is_none());
    job.start(&ctx);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn failed_thread_spawn_retains_the_unstarted_owner_until_explicit_retry() {
    struct Owner(Arc<AtomicBool>);
    impl Drop for Owner {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }
    let dropped = Arc::new(AtomicBool::new(false));
    let owner = Owner(dropped.clone());
    let mut job = Job::new(Box::new(move || {
        let _owner = owner;
        Completion::Discarded(Ok(()))
    }));
    let ctx = egui::Context::default();
    job.start_using(&ctx, |_work| {
        Err(std::io::Error::other("injected spawn failure"))
    });
    assert!(job.spawn_error.is_some());
    assert!(
        !dropped.load(Ordering::SeqCst),
        "spawn failure must not drop/join the Recorder on the UI thread"
    );
    assert!(job.poll().is_none());
    job.start(&ctx);
    let deadline = Instant::now() + Duration::from_secs(2);
    while job.poll().is_none() {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert!(dropped.load(Ordering::SeqCst));
    assert!(job.spawn_error.is_none());
}
