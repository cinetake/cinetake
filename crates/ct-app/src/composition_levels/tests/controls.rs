use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

#[test]
fn pending_paused_lookup_schedules_a_delayed_retry_without_a_completion_notification() {
    let ctx = egui::Context::default();
    let delay = |status: Status| {
        // Drain the context's initial immediate repaint and the previous request.
        for _ in 0..3 {
            ctx.run_ui(Default::default(), |_| {})
                .textures_delta
                .clear();
        }
        let mut output = ctx.run_ui(Default::default(), |ui| {
            assert_eq!(pending_repaint(ui.ctx(), status.clone()), status);
        });
        output.textures_delta.clear();
        output.viewport_output[&egui::ViewportId::ROOT].repaint_delay
    };
    assert!(delay(Status::Ready([0.0; 2])) > Duration::from_millis(40));
    let pending = delay(Status::Pending);
    assert!(pending > Duration::ZERO && pending <= Duration::from_millis(40));
    assert!(delay(Status::Failed(WorkerError::WorkerFailed)) > Duration::from_millis(40));
}

#[test]
fn same_pass_status_is_stable_and_different_times_coalesce_without_wrong_peaks() {
    let fixture = support::Fixture::new(2);
    let mut project = fixture.project();
    add_bars(&mut project);
    let (entered_tx, entered) = mpsc::sync_channel(1);
    let (release, release_rx) = mpsc::sync_channel(1);
    let once = AtomicBool::new(false);
    let release_rx = std::sync::Mutex::new(release_rx);
    let mut owner = Running(CompositionLevels::with_repaint(Arc::new(move || {
        if !once.swap(true, Ordering::SeqCst) {
            let _ = entered_tx.send(());
            let _ = release_rx
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(30));
        }
    })));
    // This guard is declared after the worker, so unwind releases the callback
    // before Running's bounded stop observation and generated-media cleanup.
    struct Release(Option<mpsc::SyncSender<()>>);
    impl Drop for Release {
        fn drop(&mut self) {
            if let Some(tx) = self.0.take() {
                let _ = tx.try_send(());
            }
        }
    }
    let release = Release(Some(release));
    owner.0.sync(&project, scope(), 1);
    let ctx = egui::Context::default();
    let early = support::at_bucket_end(1);
    owner.0.status_at(&ctx, early, false);
    entered
        .recv_timeout(Duration::from_secs(30))
        .expect("worker reached first publication");
    owner.0.begin_frame();
    let later = support::at_bucket_end(100);
    assert_eq!(owner.0.status_at(&ctx, later, false), Status::Pending);
    let completed = owner.0.status_at(&ctx, early, false);
    assert_eq!(completed, Status::Ready([0.125, 0.03125]));
    assert_eq!(owner.0.frame_request, Some((later, 0)));
    let mut output = ctx.run_ui(Default::default(), |ui| {
        assert_eq!(owner.0.status_at(ui.ctx(), later, true), Status::Pending);
    });
    output.textures_delta.clear();
    assert_eq!(owner.0.frame_request, Some((later, 50)));
    assert!(
        output.viewport_output[&egui::ViewportId::ROOT].repaint_delay <= Duration::from_millis(40)
    );
    drop(release);
    support::near(
        owner.peak(later),
        [0.0625, 0.015625],
        "later time after callback release",
    );
    support::near(owner.peak(early), [0.125, 0.03125], "backward cached time");
}

#[test]
fn refresh_and_retry_commands_are_runtime_only() {
    let ctx = egui::Context::default();
    let mut unused = CompositionLevels::new(&ctx);
    unused.sync(&Project::default(), scope(), 1);
    unused.refresh();
    assert!(
        unused.worker.is_none(),
        "refresh without bars never starts analysis"
    );
    let mut app =
        crate::EditorApp::new_with_audio(&ctx, crate::app::tests::settings(), None, None, || None);
    let mut project = Project::default();
    add_bars(&mut project);
    app.doc = crate::document::Document::new(project, None);
    app.sync_composition_levels();
    let before = (
        app.doc.editor.undo_id(),
        app.doc.editor.revision(),
        app.doc.is_dirty(),
        app.project().clone(),
    );
    commands::Command::Refresh.execute(&mut app);
    app.composition_levels.startup_error = Some(WorkerError::WorkerFailed);
    commands::Command::Retry.execute(&mut app);
    let after = (
        app.doc.editor.undo_id(),
        app.doc.editor.revision(),
        app.doc.is_dirty(),
        app.project().clone(),
    );
    // Transfer to the fixture cleanup guard before assertions that may unwind.
    let owner = std::mem::replace(&mut app.composition_levels, CompositionLevels::new(&ctx));
    drop(Running(owner));
    assert_eq!(after, before);
}
