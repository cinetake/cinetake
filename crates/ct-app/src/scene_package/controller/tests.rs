use super::*;
use crate::{document::Document, settings::Settings};
use ct_model::{Clip, ClipSource};

#[cfg(windows)]
mod native;

fn fixture() -> (EditorApp, egui::Context) {
    let ctx = egui::Context::default();
    let mut app = EditorApp::new_without_playback(
        &ctx,
        Settings {
            language: Some(ct_i18n::Language::English),
            ..Default::default()
        },
        None,
        None,
    );
    let mut project = Project::default();
    project.settings.canvas = [32, 32];
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Color([20, 40, 80, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    app.doc = Document::new(project, None);
    (app, ctx)
}

#[cfg(windows)]
#[test]
fn outgoing_review_is_read_only_even_for_locked_source_tracks() {
    let (mut app, _) = fixture();
    app.doc
        .editor
        .apply_edit("lock source", |p| {
            p.timeline.tracks[0].locked = true;
            Ok(())
        })
        .unwrap();
    let project = app.root_project().clone();
    let revision = app.doc.editor.revision();
    assert!(can_open(&app));
    open(&mut app);
    assert!(app.scene_package.is_open());
    assert!(!app.is_enabled(crate::actions::Action::Delete));
    assert!(!app.is_enabled(crate::actions::Action::SaveProject));
    close(&mut app);
    assert_eq!(app.root_project(), &project);
    assert_eq!(app.doc.editor.revision(), revision);
    assert!(app.doc.editor.can_undo());
}

#[cfg(windows)]
#[test]
fn equal_numbered_editor_replacement_and_away_back_selection_refuse_old_review() {
    let (mut app, ctx) = fixture();
    open(&mut app);
    let replacement = app.doc.editor.clone();
    assert_eq!(app.doc.editor.revision(), replacement.revision());
    app.doc.editor = replacement;
    update(&mut app, &ctx);
    assert_eq!(app.scene_package.status, "scene-package-stale");
    close(&mut app);
    open(&mut app);
    selection_changed(&mut app);
    selection_changed(&mut app);
    update(&mut app, &ctx);
    assert_eq!(app.scene_package.status, "scene-package-stale");
    assert!(app.scene_package.ready.is_none());
}

#[cfg(windows)]
#[test]
fn closing_revokes_immediately_and_retains_job_until_joined() {
    let (mut app, ctx) = fixture();
    open(&mut app);
    let (tx, rx) = std::sync::mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let signal = cancel.clone();
    let thread = std::thread::spawn(move || {
        rx.recv().unwrap();
        Outcome::Prepared(Err("held owned cancellation".into()))
    });
    app.scene_package.worker = Some(Worker {
        cancel,
        thread: Some(thread),
    });
    close(&mut app);
    assert!(signal.load(Ordering::Acquire));
    assert!(app.scene_package.is_busy());
    assert!(!can_open(&app));
    assert!(app.scene_package.ready.is_none());
    tx.send(()).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while app.scene_package.is_busy() {
        update(&mut app, &ctx);
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert!(app.scene_package.ready.is_none());
    assert!(can_open(&app));
}

#[test]
fn another_export_modal_is_not_replaced_to_admit_a_package() {
    let (mut app, _) = fixture();
    // Opening another editor workflow is refused rather than finishing its edit.
    app.state.export_dialog = Some(crate::ui::export_dialog::ExportDialog::new(&app));
    let revision = app.doc.editor.revision();
    open(&mut app);
    assert!(!app.scene_package.is_open());
    assert_eq!(revision, app.doc.editor.revision());
}

#[cfg(not(windows))]
#[test]
fn outgoing_recording_review_requires_a_supported_platform() {
    let (mut app, _) = fixture();
    assert!(!can_open(&app));
    open(&mut app);
    assert!(!app.scene_package.is_open());
}
