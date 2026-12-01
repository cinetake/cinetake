//! Dropped files and close requests while a dialog, an export or another
//! background worker owns the window. Every file lives in a private temp folder.

use super::tests::{TestHarness, app, harness};
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[derive(Debug)]
struct DroppedPath(PathBuf);

impl egui::DroppedFile for DroppedPath {
    fn path(&self) -> &std::path::Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|error| error.to_string())
    }
}

fn drop_file(h: &mut TestHarness, path: &std::path::Path) {
    h.input_mut()
        .dropped_files
        .push(Arc::new(DroppedPath(path.to_owned())));
    h.step();
}

fn request_close(h: &mut TestHarness) -> Vec<ViewportCommand> {
    h.input_mut()
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .events
        .push(egui::ViewportEvent::Close);
    h.step();
    commands(h)
}

/// A close request from the taskbar while the window is minimized. eframe then runs
/// only `App::logic` and closes the window unless that cancels the close.
fn close_while_minimized(h: &mut TestHarness) -> Vec<ViewportCommand> {
    let mut input = egui::RawInput::default();
    let viewport = input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
    viewport.minimized = Some(true);
    viewport.events.push(egui::ViewportEvent::Close);
    let ctx = h.ctx.clone();
    let mut frame = eframe::Frame::_new_kittest();
    let output = ctx.run_logic(&input, |ctx| {
        assert_eq!(ctx.input(|i| i.viewport().visible()), Some(false));
        eframe::App::logic(app(h), ctx, &mut frame);
    });
    output
        .viewport_commands
        .get(&egui::ViewportId::ROOT)
        .cloned()
        .unwrap_or_default()
}

fn restores(commands: &[ViewportCommand]) -> bool {
    commands.contains(&ViewportCommand::Minimized(false))
        && commands.contains(&ViewportCommand::Visible(true))
        && commands.contains(&ViewportCommand::Focus)
}

/// Steps until the window sends itself a close request.
fn await_close(h: &mut TestHarness) {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        h.step();
        if commands(h).contains(&ViewportCommand::Close) {
            return;
        }
        assert!(Instant::now() < until, "the close request must follow");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn commands(h: &TestHarness) -> Vec<ViewportCommand> {
    h.output()
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map(|viewport| viewport.commands.clone())
        .unwrap_or_default()
}

/// An export that runs until it is cancelled. It reports its cancel flag and owns
/// a staging folder. After the cancellation it removes that folder once the
/// returned sender releases it (or is dropped), like a slow engine cleanup.
fn hold_export(
    h: &mut TestHarness,
    staging: PathBuf,
) -> (Arc<AtomicBool>, crossbeam_channel::Sender<()>) {
    let (started, cancel) = crossbeam_channel::bounded(1);
    let (release, released) = crossbeam_channel::bounded::<()>(1);
    let ctx = h.ctx.clone();
    let output = staging.with_extension("mp4");
    let run = ui::export_dialog::ExportRun::launch(&ctx, output, move |cancel, _| {
        std::fs::create_dir(&staging).unwrap();
        started.send(cancel.clone()).unwrap();
        let until = Instant::now() + Duration::from_secs(20);
        while !cancel.load(Ordering::Relaxed) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = released.recv_timeout(Duration::from_secs(20));
        std::fs::remove_dir_all(&staging).unwrap();
        Err("cancelled".into())
    })
    .unwrap();
    app(h).state.export_run = Some(run);
    (
        cancel.recv_timeout(Duration::from_secs(10)).unwrap(),
        release,
    )
}

#[test]
fn a_project_dropped_during_an_export_neither_replaces_the_document_nor_cancels_it() {
    let directory = tempfile::tempdir().unwrap();
    let dropped = directory.path().join("dropped.ctproj");
    Project::default().save(&dropped).unwrap();
    let mut h = harness();
    let (cancel, release) = hold_export(&mut h, directory.path().join(".ct-export-test"));
    let document = app(&mut h).doc.instance_id();
    drop_file(&mut h, &dropped);
    h.step();
    let a = app(&mut h);
    assert!(a.state.export_run.is_some(), "the export keeps running");
    assert!(!cancel.load(Ordering::Relaxed));
    assert_eq!(a.doc.instance_id(), document, "the document stays");
    assert_eq!(a.state.pending, None);
    drop(release);
    a.state.export_run.as_mut().unwrap().join_owned();
}

#[test]
fn media_dropped_during_a_recovery_offer_is_not_imported() {
    let directory = tempfile::tempdir().unwrap();
    let checkpoint = directory.path().join("untitled.ctproj");
    Project::default().save(&checkpoint).unwrap();
    let media = directory.path().join("dropped.png");
    std::fs::write(&media, b"never probed").unwrap();
    let mut h = harness();
    app(&mut h).state.recovery = vec![checkpoint.clone()];
    h.step();
    assert!(app(&mut h).can_offer_recovery());
    drop_file(&mut h, &media);
    h.step();
    let a = app(&mut h);
    // Recovering replaces the document: an import into it would be lost.
    assert!(a.media.entries().is_empty(), "nothing is queued for import");
    assert!(!a.doc.is_dirty());
    assert_eq!(a.state.recovery, [checkpoint]);
}

#[test]
fn closing_during_an_export_waits_until_its_staging_files_are_gone() {
    let directory = tempfile::tempdir().unwrap();
    let staging = directory.path().join(".ct-export-test");
    let mut h = harness();
    let (cancel, release) = hold_export(&mut h, staging.clone());
    assert!(staging.is_dir());
    let first = request_close(&mut h);
    assert!(first.contains(&ViewportCommand::CancelClose));
    assert!(!first.contains(&ViewportCommand::Close));
    assert!(cancel.load(Ordering::Relaxed), "closing cancels the export");
    assert!(app(&mut h).state.notice.is_some(), "the wait is explained");
    // The window closes only after the worker has cleaned up and ended.
    h.step();
    assert!(!commands(&h).contains(&ViewportCommand::Close));
    assert!(staging.is_dir());
    drop(release);
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        h.step();
        if commands(&h).contains(&ViewportCommand::Close) {
            break;
        }
        assert!(Instant::now() < until, "the close request must follow");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!staging.exists(), "no staging folder is left behind");
    assert!(
        app(&mut h)
            .state
            .export_run
            .as_ref()
            .is_some_and(|run| run.is_finished())
    );
    // That close request runs through the ordinary checks and now passes.
    let again = request_close(&mut h);
    assert!(!again.contains(&ViewportCommand::CancelClose));
}

#[test]
fn a_second_close_request_quits_while_the_cancelled_work_still_runs() {
    let directory = tempfile::tempdir().unwrap();
    let mut h = harness();
    // The worker ignores its cancellation until `release` lets it go.
    let (cancel, release) = hold_export(&mut h, directory.path().join(".ct-export-test"));
    let first = request_close(&mut h);
    assert!(first.contains(&ViewportCommand::CancelClose));
    assert!(cancel.load(Ordering::Relaxed));
    let notice = app(&mut h).state.notice.clone().expect("the wait is shown");
    assert!(
        notice.text.contains("Close again"),
        "the way out is explained: {}",
        notice.text
    );
    h.step();
    assert!(!commands(&h).contains(&ViewportCommand::Close));
    // Stuck work must not keep the app open: the user closes again.
    let second = request_close(&mut h);
    assert!(
        !second.contains(&ViewportCommand::CancelClose),
        "the second close request closes the window"
    );
    drop(release);
    app(&mut h).state.export_run.as_mut().unwrap().join_owned();
}

#[test]
fn discarded_work_gets_no_checkpoint_while_closing_waits_but_new_edits_ask_again() {
    let directory = tempfile::tempdir().unwrap();
    let checkpoint = directory.path().join("autosave.ctproj");
    let mut h = harness();
    let (cancel, release) = hold_export(&mut h, directory.path().join(".ct-export-test"));
    let edit = |h: &mut TestHarness| {
        app(h).edit("Add track", |project| {
            project.timeline.add_track(0);
            Ok(())
        });
    };
    edit(&mut h);
    request_close(&mut h);
    // "Don't Save" in the question.
    let a = app(&mut h);
    let quit = a
        .state
        .pending
        .take()
        .expect("the unsaved-changes question");
    assert_eq!(quit, Pending::Quit);
    a.perform(quit);
    let waiting = request_close(&mut h);
    assert!(waiting.contains(&ViewportCommand::CancelClose));
    assert!(cancel.load(Ordering::Relaxed));
    // The autosave interval passes while closing waits for the export.
    app(&mut h).doc.make_autosave_due_at(checkpoint.clone());
    h.step();
    assert!(
        !checkpoint.exists(),
        "discarded work is not offered for recovery at the next start"
    );
    // An edit while closing waits is new work: crash protection covers it and
    // the final close asks about it again instead of dropping it.
    edit(&mut h);
    app(&mut h).doc.make_autosave_due_at(checkpoint.clone());
    h.step();
    assert!(checkpoint.is_file(), "the new edit is protected");
    drop(release);
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        h.step();
        if commands(&h).contains(&ViewportCommand::Close) {
            break;
        }
        assert!(Instant::now() < until, "the close request must follow");
        std::thread::sleep(Duration::from_millis(5));
    }
    let last = request_close(&mut h);
    assert!(last.contains(&ViewportCommand::CancelClose));
    let a = app(&mut h);
    assert_eq!(a.state.pending, Some(Pending::Quit), "asked again");
    // "Don't Save" again: now the window closes and leaves no checkpoint.
    let quit = a.state.pending.take().unwrap();
    a.perform(quit);
    assert!(!checkpoint.exists());
    let closed = request_close(&mut h);
    assert!(!closed.contains(&ViewportCommand::CancelClose));
}

#[test]
fn closing_with_unsaved_changes_asks_before_it_cancels_an_export() {
    let directory = tempfile::tempdir().unwrap();
    let mut h = harness();
    let (cancel, release) = hold_export(&mut h, directory.path().join(".ct-export-test"));
    app(&mut h).edit("Add track", |project| {
        project.timeline.add_track(0);
        Ok(())
    });
    let commands = request_close(&mut h);
    assert!(commands.contains(&ViewportCommand::CancelClose));
    assert_eq!(app(&mut h).state.pending, Some(Pending::Quit));
    assert!(
        !cancel.load(Ordering::Relaxed),
        "Cancel in the question keeps the export"
    );
    app(&mut h).state.pending = None;
    drop(release);
    app(&mut h).state.export_run.as_mut().unwrap().join_owned();
}

#[test]
fn closing_the_minimized_window_during_an_export_restores_it_and_waits_for_the_export() {
    let directory = tempfile::tempdir().unwrap();
    let staging = directory.path().join(".ct-export-test");
    let mut h = harness();
    let (cancel, release) = hold_export(&mut h, staging.clone());
    let hidden = close_while_minimized(&mut h);
    assert!(
        hidden.contains(&ViewportCommand::CancelClose),
        "the process must not exit under the running export"
    );
    assert!(restores(&hidden), "the window comes back: {hidden:?}");
    assert!(staging.is_dir());
    // The restored window closes again through the ordinary checks.
    h.step();
    assert!(commands(&h).contains(&ViewportCommand::Close));
    h.step();
    assert!(
        !commands(&h).contains(&ViewportCommand::Close),
        "the close is sent once"
    );
    let first = request_close(&mut h);
    assert!(first.contains(&ViewportCommand::CancelClose));
    assert!(cancel.load(Ordering::Relaxed), "closing cancels the export");
    assert!(app(&mut h).state.notice.is_some(), "the wait is explained");
    drop(release);
    await_close(&mut h);
    assert!(!staging.exists(), "no staging folder is left behind");
    let last = request_close(&mut h);
    assert!(!last.contains(&ViewportCommand::CancelClose));
}

#[test]
fn closing_the_minimized_window_with_unsaved_changes_asks_first() {
    let mut h = harness();
    app(&mut h).edit("Add track", |project| {
        project.timeline.add_track(0);
        Ok(())
    });
    h.step();
    let hidden = close_while_minimized(&mut h);
    assert!(hidden.contains(&ViewportCommand::CancelClose));
    assert!(
        restores(&hidden),
        "the question needs the window: {hidden:?}"
    );
    h.step();
    assert!(commands(&h).contains(&ViewportCommand::Close));
    let shown = request_close(&mut h);
    assert!(shown.contains(&ViewportCommand::CancelClose));
    assert_eq!(app(&mut h).state.pending, Some(Pending::Quit));
}

#[test]
fn closing_the_minimized_window_of_a_clean_idle_editor_closes_at_once() {
    let mut h = harness();
    let hidden = close_while_minimized(&mut h);
    assert!(
        hidden.is_empty(),
        "nothing to ask or wait for: eframe closes the window: {hidden:?}"
    );
    h.step();
    assert!(!commands(&h).contains(&ViewportCommand::Close));
}

#[test]
fn closing_the_minimized_window_again_while_closing_waits_quits_at_once() {
    let directory = tempfile::tempdir().unwrap();
    let mut h = harness();
    // The worker ignores its cancellation until `release` lets it go.
    let (cancel, release) = hold_export(&mut h, directory.path().join(".ct-export-test"));
    let first = request_close(&mut h);
    assert!(first.contains(&ViewportCommand::CancelClose));
    assert!(cancel.load(Ordering::Relaxed));
    // The user minimizes the waiting window and closes it from the taskbar.
    let hidden = close_while_minimized(&mut h);
    assert!(hidden.contains(&ViewportCommand::CancelClose));
    assert!(restores(&hidden));
    h.step();
    assert!(commands(&h).contains(&ViewportCommand::Close));
    // As a second close request it quits instead of waiting again.
    let second = request_close(&mut h);
    assert!(
        !second.contains(&ViewportCommand::CancelClose),
        "the second close request closes the window"
    );
    drop(release);
    app(&mut h).state.export_run.as_mut().unwrap().join_owned();
}

#[test]
fn a_failing_autosave_is_shown_once() {
    let directory = tempfile::tempdir().unwrap();
    let blocked = directory.path().join("not-a-directory");
    std::fs::write(&blocked, b"preserve").unwrap();
    let mut h = harness();
    let change = |h: &mut TestHarness| {
        let a = app(h);
        a.edit("Add track", |project| {
            project.timeline.add_track(0);
            Ok(())
        });
        a.doc.make_autosave_due_at(blocked.join("autosave.ctproj"));
        h.step();
    };
    change(&mut h);
    let notice = app(&mut h)
        .state
        .notice
        .clone()
        .expect("the failure is shown");
    assert!(notice.is_error);
    assert!(
        notice.text.starts_with("Autosave failed"),
        "{}",
        notice.text
    );
    app(&mut h).state.notice = None;
    change(&mut h);
    assert!(
        app(&mut h).state.notice.is_none(),
        "a retry that fails again stays quiet"
    );
    assert_eq!(std::fs::read(&blocked).unwrap(), b"preserve");
}
