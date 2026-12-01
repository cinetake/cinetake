//! Actual frame-command dispatcher and dialog with held generated work.

use super::*;
use std::time::{Duration, Instant};

mod caption_fade_durations;
mod ui_fixture;

#[test]
fn frame_export_returns_a_complete_ui_frame_and_cancel_reaches_its_fixed_snapshot() {
    ui_fixture::held(false);
}

#[test]
fn dropping_the_frame_export_owner_requests_cancellation_without_waiting_for_work() {
    ui_fixture::held(true);
}

#[test]
fn frame_worker_panic_settles_the_existing_export_dialog() {
    let ctx = Context::default();
    let mut app = ui_fixture::app(&ctx);
    let directory = tempfile::tempdir().unwrap();
    assert!(start_frame_with(
        &ctx,
        &mut app,
        directory.path().join("panic.png"),
        |_, _| { panic!("generated frame worker panic") }
    ));
    let deadline = Instant::now() + Duration::from_secs(5);
    while app
        .state
        .export_run
        .as_ref()
        .is_some_and(|run| run.result.is_none())
        && Instant::now() < deadline
    {
        ctx.run_ui(Default::default(), |ui| {
            super::super::show(ui.ctx(), &mut app)
        })
        .drop_without_applying_deltas();
        std::thread::yield_now();
    }
    assert_eq!(
        app.state
            .export_run
            .as_ref()
            .and_then(|run| run.result.as_ref()),
        Some(&Err(tr("export-worker-failed")))
    );
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
}

#[test]
fn frame_job_rejects_an_existing_destination_without_calling_work() {
    let ctx = Context::default();
    let mut app = ui_fixture::app(&ctx);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("protected.png");
    std::fs::write(&path, b"previous output").unwrap();
    assert!(!start_frame_with(&ctx, &mut app, path.clone(), |_, _| {
        panic!("an existing destination must not dispatch work")
    }));
    assert!(app.state.export_run.is_none());
    assert_eq!(std::fs::read(path).unwrap(), b"previous output");
}
