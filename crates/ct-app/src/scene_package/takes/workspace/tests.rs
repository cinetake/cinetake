//! Generated ordinary documents and in-memory editor authority; no device capture.
use super::*;
use crate::settings::Settings;
use ct_model::{MediaId, MediaInfo, MediaItem, Time};

fn app(directory: &Path) -> EditorApp {
    let settings_file = directory.join("owned-settings.json");
    std::fs::write(&settings_file, b"owned sentinel: never save settings here").unwrap();
    EditorApp::new_without_playback(
        &egui::Context::default(),
        Settings {
            language: Some(ct_i18n::Language::English),
            show_tools: false,
            recent_projects: vec![directory.join("previous.ctproj")],
            ..Default::default()
        },
        Some(settings_file),
        None,
    )
}
fn create(app: &mut EditorApp, path: &Path) -> Workspace {
    Workspace::create(app, path, [320, 180], FrameRate { num: 25, den: 1 }, 44_100).unwrap()
}
fn unchanged(
    app: &EditorApp,
) -> (
    EditorOwner,
    u64,
    u64,
    u64,
    Project,
    Option<PathBuf>,
    Settings,
    bool,
    bool,
) {
    (
        app.doc.editor.owner(),
        app.doc.instance_id(),
        app.doc.editor.identity_epoch(),
        app.doc.editor.revision(),
        app.root_project().clone(),
        app.doc.path.clone(),
        app.settings.clone(),
        app.doc.editor.can_undo(),
        app.doc.editor.can_redo(),
    )
}
fn change(app: &mut EditorApp) {
    app.doc
        .editor
        .apply_root_edit("Owned edit", |project| {
            project
                .timeline
                .add_marker(Time::ZERO, "retained editable marker");
            Ok(())
        })
        .unwrap();
}
#[test]
fn create_edit_save_reopen_uses_ordinary_projects_and_preserves_settings() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = app(directory.path());
    let settings = app.settings.clone();
    let original = app.doc.instance_id();
    let path = directory.path().join("take-A.ctproj");
    let workspace = create(&mut app, &path);
    assert_ne!(app.doc.instance_id(), original);
    assert!(workspace.matches(&app));
    assert_eq!(app.settings, settings);
    assert!(!app.doc.is_dirty());
    assert!(!app.doc.editor.can_undo());
    let first = workspace.snapshot(&app).unwrap();
    assert_eq!(first.settings.canvas, [320, 180]);
    assert_eq!(first.settings.sample_rate, 44_100);
    assert_eq!(first.settings.frame_rate, FrameRate { num: 25, den: 1 });
    assert_eq!(Project::load(&path).unwrap(), first);
    change(&mut app);
    let edited = workspace.snapshot(&app).unwrap();
    assert!(app.doc.is_dirty());
    assert!(app.doc.editor.can_undo());
    app.doc.save_as(workspace.path()).unwrap();
    let reopened = Workspace::open(&mut app, &path).unwrap();
    assert!(!workspace.matches(&app));
    assert!(workspace.refresh(&app).is_err());
    assert_eq!(reopened.snapshot(&app).unwrap(), edited);
    assert!(!app.doc.is_dirty());
    assert!(!app.doc.editor.can_undo());
    assert_eq!(app.settings, settings);
    assert_eq!(
        std::fs::read(directory.path().join("owned-settings.json")).unwrap(),
        b"owned sentinel: never save settings here"
    );
}
#[test]
fn collision_invalid_open_and_invalid_settings_preserve_exact_editor_and_files() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = app(directory.path());
    let path = directory.path().join("existing.ctproj");
    std::fs::write(&path, b"preserve exact existing bytes").unwrap();
    let before = unchanged(&app);
    assert!(Workspace::create(&mut app, &path, [320, 180], FrameRate::FPS_30, 48_000).is_err());
    assert_eq!(unchanged(&app), before);
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"preserve exact existing bytes"
    );
    assert!(Workspace::open(&mut app, &path).is_err());
    assert_eq!(unchanged(&app), before);
    let fresh = directory.path().join("fresh.ctproj");
    for (canvas, fps, rate) in [
        ([0, 180], FrameRate::FPS_30, 48_000),
        ([320, 180], FrameRate { num: 0, den: 1 }, 48_000),
        ([320, 180], FrameRate::FPS_30, 96_000),
    ] {
        assert!(matches!(
            Workspace::create(&mut app, &fresh, canvas, fps, rate),
            Err(WorkspaceError::InvalidSettings)
        ));
        assert!(!fresh.exists());
        assert_eq!(unchanged(&app), before);
    }
    assert!(matches!(
        Workspace::create(
            &mut app,
            &directory.path().join("wrong.txt"),
            [320, 180],
            FrameRate::FPS_30,
            48_000
        ),
        Err(WorkspaceError::InvalidPath)
    ));
    assert!(matches!(
        Workspace::create(
            &mut app,
            Path::new("relative.ctproj"),
            [320, 180],
            FrameRate::FPS_30,
            48_000
        ),
        Err(WorkspaceError::InvalidPath)
    ));
    assert_eq!(unchanged(&app), before);
}
#[test]
fn clean_live_gesture_dirty_state_and_deferred_import_refuse_without_finishing() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = app(directory.path());
    let current = create(&mut app, &directory.path().join("current.ctproj"));
    let new = directory.path().join("new.ctproj");
    app.edit_project_live_from_start(egui::Id::new("owned no-op control"), "Owned no-op", |_| {
        Ok(())
    });
    assert!(app.has_open_live_edit());
    assert!(!app.doc.is_dirty());
    let before = unchanged(&app);
    assert!(matches!(
        Workspace::create(&mut app, &new, [160, 90], FrameRate::FPS_30, 48_000),
        Err(WorkspaceError::Busy)
    ));
    assert!(current.snapshot(&app).is_err());
    assert!(app.has_open_live_edit());
    assert_eq!(unchanged(&app), before);
    assert!(!new.exists());
    app.finish_live_edit();
    change(&mut app);
    let before = unchanged(&app);
    assert!(matches!(
        Workspace::open(&mut app, current.path()),
        Err(WorkspaceError::Dirty)
    ));
    assert!(matches!(
        Workspace::create(&mut app, &new, [160, 90], FrameRate::FPS_30, 48_000),
        Err(WorkspaceError::Dirty)
    ));
    assert_eq!(unchanged(&app), before);
    app.doc.save_as(current.path()).unwrap();
    let pending = MediaItem {
        id: MediaId(45),
        path: directory.path().join("generated-pending.mkv"),
        name: "pending".into(),
        info: MediaInfo {
            duration: Time::ZERO,
            container: "synthetic".into(),
            video: vec![],
            audio: vec![],
            file_size: 0,
            is_still_image: false,
        },
        cursor: None,
        provenance: None,
    };
    app.media.push_ready(pending.clone());
    let before = unchanged(&app);
    assert!(matches!(
        Workspace::create(&mut app, &new, [160, 90], FrameRate::FPS_30, 48_000),
        Err(WorkspaceError::Busy)
    ));
    assert_eq!(unchanged(&app), before);
    assert_eq!(app.media.take_ready(), vec![pending]);
    assert!(!new.exists());
}
#[test]
fn root_canvas_edit_is_one_undo_and_explicit_refresh_recovers_the_old_snapshot() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = app(directory.path());
    let workspace = create(&mut app, &directory.path().join("editable.ctproj"));
    let original = workspace.snapshot(&app).unwrap();
    let before = unchanged(&app);
    assert!(
        !workspace
            .apply_canvas(&mut app, [320, 180], FrameRate { num: 25, den: 1 }, 44_100)
            .unwrap()
    );
    assert_eq!(unchanged(&app), before);
    assert!(
        workspace
            .apply_canvas(&mut app, [180, 320], FrameRate::FPS_30, 48_000)
            .unwrap()
    );
    let changed = workspace.snapshot(&app).unwrap();
    assert_ne!(changed, original);
    assert_eq!(changed.settings.canvas, [180, 320]);
    assert_eq!(changed.settings.sample_rate, 48_000);
    assert_eq!(changed.timeline, original.timeline);
    assert!(app.doc.editor.can_undo());
    assert!(app.doc.editor.undo());
    assert!(!app.doc.editor.can_undo());
    assert!(!app.doc.is_dirty());
    assert!(!workspace.matches(&app));
    assert!(matches!(
        workspace.snapshot(&app),
        Err(WorkspaceError::WrongOwner)
    ));
    let back = workspace.refresh(&app).unwrap();
    assert_eq!(back.snapshot(&app).unwrap(), original);
    assert!(app.doc.editor.redo());
    assert!(!back.matches(&app));
    assert_eq!(back.refresh(&app).unwrap().snapshot(&app).unwrap(), changed);
}
#[test]
fn path_rebinding_and_same_id_editor_replacement_cannot_reuse_workspace_authority() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = app(directory.path());
    let workspace = create(&mut app, &directory.path().join("original.ctproj"));
    let other = directory.path().join("other.ctproj");
    app.doc.save_as_new(&other).unwrap();
    assert!(!workspace.matches(&app));
    assert!(matches!(
        workspace.refresh(&app),
        Err(WorkspaceError::WrongOwner)
    ));
    let reopened = Workspace::open(&mut app, &other).unwrap();
    let instance = app.doc.instance_id();
    app.doc.editor = app.doc.editor.clone();
    assert_eq!(app.doc.instance_id(), instance);
    assert!(!reopened.matches(&app));
    assert!(matches!(
        reopened.refresh(&app),
        Err(WorkspaceError::WrongOwner)
    ));
}

mod guards;
