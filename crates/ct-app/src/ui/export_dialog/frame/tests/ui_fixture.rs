use super::*;
use egui_kittest::{Harness, kittest::Queryable};
use std::sync::mpsc;

pub(super) fn app(ctx: &Context) -> EditorApp {
    let settings = crate::settings::Settings {
        language: Some(ct_i18n::Language::English),
        ..Default::default()
    };
    let mut app = EditorApp::new_with_audio(ctx, settings, None, None, || None);
    let mut project = Project::default();
    project.settings.canvas = [64, 48];
    project.settings.background = [12, 23, 34, 255];
    app.doc = crate::document::Document::new(project, None);
    app.state.playhead = Time::from_seconds(0.5);
    assert!(app.recording_registry().is_none());
    assert!(app.window_handle.is_none());
    app
}

pub(super) fn held(drop_owner: bool) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("held.png");
    let captured_path = path.clone();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (checked_tx, checked_rx) = mpsc::channel();
    let (ended_tx, ended_rx) = mpsc::channel();
    let (snapshot_tx, snapshot_rx) = mpsc::channel();
    let entered = Arc::new(AtomicBool::new(false));
    let ended = Arc::new(AtomicBool::new(false));
    let (work_entered, work_ended) = (entered.clone(), ended.clone());
    let work = move |task: FrameTask, cancel: Arc<AtomicBool>| {
        struct Ended(Arc<AtomicBool>, mpsc::Sender<()>);
        impl Drop for Ended {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Release);
                let _ = self.1.send(());
            }
        }
        let _ended = Ended(work_ended, ended_tx);
        work_entered.store(true, Ordering::Release);
        let _ = entered_tx.send(());
        release_rx
            .recv_timeout(Duration::from_secs(8))
            .expect("controller always releases work");
        let _ = snapshot_tx.send((task, cancel.load(Ordering::Acquire)));
        Err("generated cancelled frame job".to_string())
    };
    let controller = std::thread::spawn(move || {
        let began = entered_rx.recv_timeout(Duration::from_secs(5)).is_ok();
        let observed = began && checked_rx.recv_timeout(Duration::from_secs(2)).is_ok();
        let _ = release_tx.send(());
        (began, observed)
    });
    let mut work = Some(work);
    let driven = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1100.0, 760.0))
            .build_ui_state(
                move |ui, state: &mut Option<EditorApp>| {
                    let app = state.get_or_insert_with(|| app(ui.ctx()));
                    if let Some(work) = work.take() {
                        assert!(start_frame_with(ui.ctx(), app, captured_path.clone(), work));
                    }
                    app.show(ui);
                },
                None,
            );
        let deadline = Instant::now() + Duration::from_secs(5);
        while !entered.load(Ordering::Acquire) && Instant::now() < deadline {
            harness.run_steps(1);
            std::thread::yield_now();
        }
        if !ended.load(Ordering::Acquire) {
            // Alter the live document only after the background task is held.
            // The worker must still receive the earlier root snapshot and time.
            let current = harness.state_mut().as_mut().unwrap();
            current.doc = crate::document::Document::new(Project::default(), None);
            current.state.playhead = Time::from_seconds(7.0);
            if drop_owner {
                current.state.export_run = None;
            } else {
                harness
                    .get_by_role_and_label(egui::accesskit::Role::Button, &tr("dialog-cancel"))
                    .click();
            }
            harness.run_steps(2);
            // This observation occurs after complete UI frames, never inside ui().
            if entered.load(Ordering::Acquire) && !ended.load(Ordering::Acquire) {
                let _ = checked_tx.send(());
            }
        }
        harness
    }));
    // Disconnect wakes the controller even if an accessibility assertion panicked.
    drop(checked_tx);
    let controlled = controller.join();
    let completed = ended_rx.recv_timeout(Duration::from_secs(5));
    let snapshot = snapshot_rx.recv_timeout(Duration::from_secs(5));
    let mut harness = match driven {
        Ok(h) => h,
        Err(panic) => std::panic::resume_unwind(panic),
    };
    let (began, observed) = controlled.expect("release controller returned");
    completed.expect("generated worker cleanup returned after release");
    let (snapshot, cancelled) = snapshot.expect("worker kept its accepted snapshot");
    let deadline = Instant::now() + Duration::from_secs(5);
    while harness
        .state()
        .as_ref()
        .unwrap()
        .state
        .export_run
        .as_ref()
        .is_some_and(|run| run.result.is_none())
        && Instant::now() < deadline
    {
        harness.run_steps(1);
        std::thread::yield_now();
    }
    assert!(
        began && observed,
        "frame command blocked the complete UI frame while work was held"
    );
    assert!(
        cancelled,
        "Cancel/owner Drop must signal the accepted background task"
    );
    assert_eq!(snapshot.path, path);
    assert_eq!(snapshot.project_path, None);
    assert_eq!(snapshot.time, Time::from_seconds(0.5));
    assert_eq!(snapshot.size, [64, 48]);
    assert_eq!(snapshot.project.settings.canvas, [64, 48]);
    assert_eq!(snapshot.project.settings.background, [12, 23, 34, 255]);
    let current = harness.state().as_ref().unwrap();
    if drop_owner {
        assert!(current.state.export_run.is_none());
    } else {
        assert_eq!(
            current
                .state
                .export_run
                .as_ref()
                .and_then(|run| run.result.as_ref()),
            Some(&Err("generated cancelled frame job".to_string()))
        );
    }
    assert!(!path.exists());
}
