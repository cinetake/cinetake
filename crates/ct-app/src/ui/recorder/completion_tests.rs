//! Finalizer failures retain ownership until the UI consumes their result.
use super::*;

#[test]
fn panicking_worker_reports_once_and_keeps_the_pending_recovery_lease() {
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
    let mut pending = Pending::with_work(
        Operation::Stop,
        files,
        Some(lease),
        Box::new(|| panic!("injected finalizer panic")),
    );
    let ctx = egui::Context::default();
    pending.job.start(&ctx);
    let deadline = Instant::now() + Duration::from_secs(2);
    let result = loop {
        if let Some(result) = pending.job.poll() {
            break result;
        }
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    };
    assert!(matches!(result, Completion::WorkerFailed));
    assert!(
        registry.discover().unwrap().is_empty(),
        "Ready remains leased until UI consumption"
    );
    pending.job.start(&ctx);
    assert!(
        pending.job.poll().is_none(),
        "panic is one completion, not a retry"
    );
    drop(pending);
    assert_eq!(registry.discover().unwrap().len(), 1);
    directory.close().unwrap();
}

#[test]
fn discard_completion_preserves_the_project_for_success_and_failure() {
    for fail in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let pending = Pending::with_work(
            Operation::Discard,
            RecordedFiles {
                video: directory.path().join("generated.mkv"),
                cursor: directory.path().join("generated.ctcursor"),
                webcam: None,
            },
            None,
            Box::new(move || {
                Completion::Discarded(if fail {
                    Err(std::io::Error::other("injected discard failure"))
                } else {
                    Ok(())
                })
            }),
        );
        let mut h = harness(Fixture {
            app: None,
            session: Some(session(pending)),
            entered: Arc::new(AtomicBool::new(false)),
            presented: None,
            started: false,
            directory: directory.path().to_owned(),
        });
        h.run_steps(3);
        let before = h.state().app.as_ref().unwrap().root_project().clone();
        h.get_by_role_and_label(
            egui::accesskit::Role::Button,
            &format!("{}  {}", egui_phosphor::regular::STOP, tr("recorder-stop")),
        )
        .click();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            h.run_steps(1);
            let app = h.state().app.as_ref().unwrap();
            if h.state().started
                && app.recording.is_none()
                && app
                    .recording_recovery
                    .as_ref()
                    .is_none_or(|state| !state.is_busy())
            {
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        h.run_steps(5);
        assert_eq!(h.state().app.as_ref().unwrap().root_project(), &before);
        drop(h);
        directory.close().unwrap();
    }
}
