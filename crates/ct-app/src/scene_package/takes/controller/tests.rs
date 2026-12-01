use super::*;
use crate::{document::Document, settings::Settings};
use ct_model::Project;
use std::time::{Duration, Instant};

fn fixture() -> (EditorApp, egui::Context) {
    let ctx = egui::Context::default();
    let app = EditorApp::new_without_playback(
        &ctx,
        Settings {
            language: Some(ct_i18n::Language::English),
            ..Default::default()
        },
        None,
        None,
    );
    (app, ctx)
}
fn plan() -> session::Plan {
    let raw = serde_json::json!({"format":"scene-package","version":"1.0","kind":"shotlist","id":"pkg_guided","createdAt":"2026-11-11T10:00:00Z","generator":{"name":"Generated fixture","version":"1"},"requiredFeatures":[],"optionalFeatures":[],"origin":{"projectRef":"guided_project","revision":"40"},"canvas":{"width":160,"height":90,"frameRate":{"num":30,"den":1},"sampleRate":48000},"files":[],"shots":[{"id":"shot_1","order":1,"revision":"s1-a","title":"First","instruction":"Record generated material."}]});
    admission::plan_from_snapshot(&crate::scene_package::shotlist::validate_snapshot(&raw).unwrap())
        .unwrap()
}
fn wait(app: &mut EditorApp, ctx: &egui::Context) {
    let deadline = Instant::now() + Duration::from_secs(12);
    while app.takes.is_busy() {
        update(app, ctx);
        assert!(Instant::now() < deadline, "{:?}", app.takes.status);
        std::thread::sleep(Duration::from_millis(1));
    }
}
fn open_owned(app: &mut EditorApp, ctx: &egui::Context, path: PathBuf) {
    open(app);
    actions::open_path(app, ctx, path, Some(plan()));
    wait(app, ctx);
    assert!(app.takes.session.is_some(), "{:?}", app.takes.status);
}
fn clock() -> String {
    "2026-11-06T08:01:10Z".into()
}

#[test]
fn session_create_workspace_binding_and_record_setup_are_inert_and_do_not_change_settings() {
    let folder = tempfile::tempdir().unwrap();
    let (mut app, ctx) = fixture();
    let settings = app.settings.clone();
    open_owned(&mut app, &ctx, folder.path().into());
    actions::new_workspace(&mut app, "shot_1").unwrap();
    let take = app.takes.session.as_ref().unwrap().snapshot().takes[0].clone();
    assert_eq!(take.number, 1);
    assert!(!take.completed);
    assert!(take.recorded_at.is_none());
    assert_eq!(app.root_project().settings.canvas, [160, 90]);
    assert!(!app.doc.is_dirty());
    let defaults = recording_defaults(&app).unwrap().unwrap();
    assert!(
        !defaults.microphone && !defaults.system_audio && !defaults.camera && !defaults.keystrokes
    );
    assert!(app.recording.is_none());
    assert!(app.state.recorder_dialog.is_none());
    app.takes.clock = clock;
    let output = recording_output(&app).unwrap().unwrap();
    let actual = recording_take(&mut app, &output).unwrap().unwrap();
    assert!(actual.is_guided());
    assert!(actual.started_at().is_none());
    actual.set(crate::automation::protocol::RecordingState::Starting);
    actual.set(crate::automation::protocol::RecordingState::Starting);
    update(&mut app, &ctx);
    assert_eq!(actual.started_at().as_deref(), Some("2026-11-06T08:01:10Z"));
    assert_eq!(
        app.takes.session.as_ref().unwrap().snapshot().takes[0]
            .recorded_at
            .as_deref(),
        Some("2026-11-06T08:01:10Z")
    );
    assert_eq!(app.settings, settings);
    assert!(!app.takes.session.as_ref().unwrap().snapshot().takes[0].completed);
}

#[test]
fn workspace_switch_refuses_dirty_editor_and_stale_public_owners_without_finishing_edits() {
    let folder = tempfile::tempdir().unwrap();
    let (mut app, ctx) = fixture();
    open_owned(&mut app, &ctx, folder.path().into());
    app.doc
        .editor
        .apply_edit("owned dirty test", |p| {
            p.settings.background = [10, 20, 30, 255];
            Ok(())
        })
        .unwrap();
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    let owner = app.doc.editor.owner();
    assert!(actions::new_workspace(&mut app, "shot_1").is_err());
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert_eq!(app.doc.editor.owner(), owner);
    app.doc = Document::new(Project::default(), None);
    actions::new_workspace(&mut app, "shot_1").unwrap();
    app.doc.editor = app.doc.editor.clone();
    assert!(recording_output(&app).is_err());
    update(&mut app, &ctx);
    assert!(app.takes.workspace.is_none());
}

#[test]
fn cancelled_owned_job_retires_before_restart_and_never_adopts_old_ui_result() {
    let folder = tempfile::tempdir().unwrap();
    let (mut app, ctx) = fixture();
    open_owned(&mut app, &ctx, folder.path().into());
    let session = app.takes.session.take().unwrap();
    app.takes.snapshot = Some(session.snapshot().clone());
    let (tx, rx) = std::sync::mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let signal = cancel.clone();
    app.takes.stamp = Some(Stamp::capture(&app));
    app.takes.worker = Some(Worker {
        cancel,
        stage: panel::JobStage::Preparing,
        thread: Some(std::thread::spawn(move || {
            rx.recv().unwrap();
            work::Completion {
                session: Some(session),
                batch: None,
                opened: false,
                prepared: false,
                published: false,
                error: None,
                recovered: None,
                verified: None,
                remembered: None,
                remembering: false,
            }
        })),
    });
    actions::execute(&mut app, &ctx, panel::Action::CloseWindow);
    assert!(signal.load(Ordering::Acquire));
    assert!(app.takes.is_busy());
    assert!(!can_open(&app));
    tx.send(()).unwrap();
    wait(&mut app, &ctx);
    assert!(!app.takes.open);
    assert!(app.takes.session.is_some());
    assert!(app.takes.ready.is_none());
}

#[test]
fn take_review_stamp_has_sticky_selection_and_strong_editor_ownership() {
    let (mut app, _) = fixture();
    let stamp = Stamp::capture(&app);
    selection_changed(&mut app);
    selection_changed(&mut app);
    assert!(!stamp.current(&app));
    let stamp = Stamp::capture(&app);
    app.doc.editor = app.doc.editor.clone();
    assert!(!stamp.current(&app));
}

mod native;

#[test]
fn cancelled_start_attempt_keeps_its_identity_and_requires_a_new_reservation() {
    let folder = tempfile::tempdir().unwrap();
    let (mut app, ctx) = fixture();
    open_owned(&mut app, &ctx, folder.path().into());
    actions::new_workspace(&mut app, "shot_1").unwrap();
    let path = recording_output(&app).unwrap().unwrap();
    let take = recording_take(&mut app, &path).unwrap().unwrap();
    take.set(crate::automation::protocol::RecordingState::Cancelled);
    update(&mut app, &ctx);
    assert!(recording_output(&app).is_err());
    let old = app.takes.session.as_ref().unwrap().snapshot().takes[0].clone();
    assert!(old.recorded_at.is_none() && !old.completed);
    actions::new_workspace(&mut app, "shot_1").unwrap();
    let state = app.takes.session.as_ref().unwrap().snapshot();
    assert_eq!(state.takes[0], old);
    assert_eq!(state.takes[1].number, 2);
    assert_ne!(state.takes[1].id, old.id);
    assert!(recording_output(&app).is_ok());
}
#[test]
fn confirm_without_a_prepared_batch_cannot_drop_the_session_lease() {
    let folder = tempfile::tempdir().unwrap();
    let (mut app, ctx) = fixture();
    open_owned(&mut app, &ctx, folder.path().into());
    let state = app.takes.session.as_ref().unwrap().snapshot().clone();
    app.takes.form.reviewed = true;
    app.takes.form.destination = Some(folder.path().join("not-published.scenepkg"));
    app.takes.stamp = Some(Stamp::capture(&app));
    actions::execute(&mut app, &ctx, panel::Action::Confirm);
    assert_eq!(app.takes.session.as_ref().unwrap().snapshot(), &state);
    assert!(!app.takes.is_busy());
    assert!(!folder.path().join("not-published.scenepkg").exists());
}
