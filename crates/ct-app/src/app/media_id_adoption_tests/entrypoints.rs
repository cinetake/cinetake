//! Actual import entrypoints must reconcile a changed root before issuing IDs.
use super::*;
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
enum ImportRoute {
    Files,
    Recording,
    Narration,
}

pub(super) fn settled_picture(app: &mut EditorApp, ctx: &Context, id: MediaId) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        app.media.poll(ctx);
        let entry = app
            .media
            .get(id)
            .expect("the queued import retains its owner");
        if let crate::media_library::EntryStatus::Failed(error) = &entry.status {
            panic!("generated BMP probing failed: {error}");
        }
        if entry.status == crate::media_library::EntryStatus::Ready && !entry.thumbnail_pending {
            let info = entry.info.as_ref().unwrap();
            assert_eq!((info.video[0].width, info.video[0].height), (4, 2));
            assert!(info.audio.is_empty());
            return;
        }
        assert!(
            Instant::now() < deadline,
            "generated BMP import did not settle"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn unsynced_import(route: ImportRoute) {
    let owned = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, tests::settings(), None, None);
    let initial = Project::default();
    let (project_path, project_bytes) = open(&mut app, owned.path(), &initial);
    app.edit_root("Generated unresolved source", |project| {
        project.timeline.insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(1000),
                ClipSource::Media {
                    media: MediaId(1),
                    video_stream: Some(0),
                    audio_stream: None,
                },
                Time::ZERO,
                Some(ms(1000)),
            ),
        )
    })
    .unwrap();
    let changed = app.root_project().clone();
    let revision = app.doc.editor.revision();
    assert_eq!(app.doc.editor.undo_id(), Some(1));
    assert!(app.media.entries().is_empty());
    assert!(changed.media.is_empty());
    let source = owned.path().join("queued-picture.bmp");
    let source_bytes = bmp(&source, [0, 0, 252]);
    // Intentionally no sync_player, show, or media.sync between edit and import.
    match route {
        ImportRoute::Files => app.import_files(vec![source.clone()]),
        ImportRoute::Recording => {
            app.import_recording(source.clone(), owned.path().join("absent-cursor.json"))
        }
        ImportRoute::Narration => ui::narration::import(&mut app, source.clone(), ms(500)),
    }
    let entry = app
        .media
        .entries()
        .iter()
        .find(|entry| entry.path == source)
        .unwrap();
    let owner = entry.id;
    assert_ne!(
        owner,
        MediaId(1),
        "the actual entrypoint must not capture an unresolved root source"
    );
    assert_ne!(owner, MediaId(0));
    assert_eq!(app.media.entries().len(), 1);
    assert_eq!(app.root_project(), &changed);
    assert_eq!(app.doc.editor.revision(), revision);
    settled_picture(&mut app, &ctx, owner);
    if matches!(route, ImportRoute::Files) {
        // Ordinary import uses the actual generated Probed result, not push_ready.
        app.adopt_imported_media();
        let actual = app.root_project().media(owner).unwrap().clone();
        assert_eq!(actual.path, source);
        assert_eq!(
            (actual.info.video[0].width, actual.info.video[0].height),
            (4, 2)
        );
        assert!(actual.info.audio.is_empty());
        assert!(app.root_project().media(MediaId(1)).is_none());
        assert!(app.root_project().validate_media_references().is_err());
        let mut expected = changed.clone();
        expected.media.push(actual);
        assert_eq!(app.root_project(), &expected);
        assert_eq!(app.doc.editor.undo_id(), Some(2));
        app.execute(&ctx, Action::Undo);
        assert_eq!(app.root_project(), &changed);
        app.execute(&ctx, Action::Undo);
        assert_eq!(app.root_project(), &initial);
        assert!(!app.doc.editor.can_undo());
        app.execute(&ctx, Action::Redo);
        assert_eq!(app.root_project(), &changed);
        app.execute(&ctx, Action::Redo);
        assert_eq!(app.root_project(), &expected);
        assert!(!app.doc.editor.can_redo());
    } else {
        // These routes only prove queued runtime ownership; BMP is not narration
        // audio and no recording/narration placement or adoption is invoked.
        assert_eq!(app.root_project(), &changed);
        assert_eq!(app.doc.editor.undo_id(), Some(1));
        assert!(!app.doc.editor.can_redo());
    }
    assert_eq!(std::fs::read(project_path).unwrap(), project_bytes);
    assert_eq!(std::fs::read(source).unwrap(), source_bytes);
}

#[test]
fn relative_open_and_save_keep_one_stable_recent_project_path() {
    let cwd = std::env::current_dir().unwrap();
    let owned = tempfile::tempdir_in(&cwd).unwrap();
    let path = owned.path().join("Schnitt.CTPROJ");
    let relative = path.strip_prefix(&cwd).unwrap();
    Project::default().save(&path).unwrap();
    assert!(crate::document::is_project_file(relative));
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, tests::settings(), None, None);
    app.settings.recent_projects.push(relative.to_owned());
    app.perform(Pending::Open(Some(relative.to_owned())));
    assert_eq!(app.settings.recent_projects, std::slice::from_ref(&path));
    assert!(app.save_to(relative));
    assert!(app.save_to(&path));
    assert_eq!(app.settings.recent_projects, [path]);
}

#[test]
fn repaired_import_retries_and_relative_source_survives_save_as() {
    let cwd = std::env::current_dir().unwrap();
    let owned = tempfile::tempdir_in(&cwd).unwrap();
    let source = owned.path().join("Bild neu.bmp");
    let relative = source.strip_prefix(&cwd).unwrap().to_owned();
    std::fs::write(&source, b"incomplete image").unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, tests::settings(), None, None);
    app.import_files(vec![relative.clone()]);
    let deadline = Instant::now() + Duration::from_secs(15);
    while app.media.is_busy() {
        assert!(Instant::now() < deadline);
        app.media.poll(&ctx);
        std::thread::sleep(Duration::from_millis(2));
    }
    let failed = &app.media.entries()[0];
    let old = failed.id;
    assert!(matches!(
        failed.status,
        crate::media_library::EntryStatus::Failed(_)
    ));
    assert!(app.root_project().media.is_empty());
    let bytes = bmp(&source, [200, 20, 80]);
    app.import_files(vec![relative, source.clone()]);
    assert_eq!(app.media.entries().len(), 1);
    let fresh = app.media.entries()[0].id;
    assert_ne!(fresh, old);
    settled_picture(&mut app, &ctx, fresh);
    app.adopt_imported_media();
    let dest = owned.path().join("project");
    std::fs::create_dir(&dest).unwrap();
    let path = dest.join("saved.ctproj");
    app.doc.save_as(&path).unwrap();
    let reopened = Project::load(&path).unwrap();
    assert_eq!(reopened.media.len(), 1);
    assert_eq!(reopened.media[0].path, source);
    assert_eq!(std::fs::read(&reopened.media[0].path).unwrap(), bytes);
    assert!(app.doc.editor.undo());
    assert!(app.root_project().media.is_empty());
    assert!(app.doc.editor.redo());
    assert_eq!(&reopened.media, &app.root_project().media);
}

#[test]
fn actual_import_files_after_unsynced_root_edit_preserves_unresolved_identity() {
    if crate::isolated_ui_test::run() {
        return;
    }
    unsynced_import(ImportRoute::Files);
}

#[test]
fn recording_import_entrypoint_observes_unsynced_root_references() {
    if crate::isolated_ui_test::run() {
        return;
    }
    unsynced_import(ImportRoute::Recording);
}

#[test]
fn narration_import_entrypoint_observes_unsynced_root_references() {
    if crate::isolated_ui_test::run() {
        return;
    }
    unsynced_import(ImportRoute::Narration);
}

#[test]
fn actual_effect_asset_apply_then_ready_adoption_keeps_the_pending_library_owner() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let owned = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, tests::settings(), None, None);
    let source = owned.path().join("effect-matte.bmp");
    let source_bytes = bmp(&source, [255, 255, 255]);
    let mut asset = Project::default();
    asset.media.push(media(11, source.clone()));
    let mut effect_clip = Clip::new(
        Time::ZERO,
        ms(1000),
        ClipSource::Color([255; 4]),
        Time::ZERO,
        None,
    );
    effect_clip.effects.matte = Some(ct_model::matte::Matte {
        source: ct_model::matte::MatteSource::Media(MediaId(11)),
        mode: ct_model::matte::MatteMode::Luma,
    });
    asset.timeline.insert_clip(0, effect_clip).unwrap();
    let library = AssetLibrary::new(owned.path().join("owned-library"));
    let entry = library
        .save("Generated matte effect", AssetKind::Effects, &asset)
        .unwrap();
    let loaded = library.load(&entry.id).unwrap();
    let before = loaded_target(owned.path(), &[5], 0, false);
    let target = before.timeline.tracks[0].clips[0].id;
    let (path, bytes) = open(&mut app, owned.path(), &before);
    app.state.library.root = Some(owned.path().join("owned-library"));
    app.state.selection = vec![target];
    let pending = app.media.reserve_id(app.doc.root_project());
    assert_eq!(pending, MediaId(6));
    ui::library::apply_entry(&mut app, &entry, None, Some(target));
    let applied = app.root_project().clone();
    assert_eq!(app.doc.editor.undo_id(), Some(1));
    let ready = media(pending.0, owned.path().join("effect-pending-ready.bmp"));
    let ready_bytes = bmp(&ready.path, [0, 252, 0]);
    app.media.push_ready(ready.clone());
    app.adopt_imported_media();
    assert_eq!(
        app.root_project().media(pending),
        Some(&ready),
        "the Effects application must not steal the pending library owner"
    );
    assert_eq!(applied.media.len(), before.media.len() + 1);
    let imported = applied.media.last().unwrap();
    assert_eq!(
        imported.id,
        MediaId(7),
        "the pending owner 6 is skipped without changing ordinary numbering"
    );
    assert_ne!(imported.id, pending);
    assert_ne!(imported.id, MediaId(5));
    assert_ne!(imported.id, MediaId(0));
    let mut expected_media = loaded.media[0].clone();
    expected_media.id = imported.id;
    assert_eq!(imported, &expected_media);
    let mut expected = before.clone();
    expected.media.push(expected_media);
    let mut effects = loaded.timeline.tracks[0].clips[0].effects.clone();
    effects.matte.as_mut().unwrap().source = ct_model::matte::MatteSource::Media(imported.id);
    expected.timeline.tracks[0].clips[0].effects = effects;
    // The private persisted model cursor is part of the full Project oracle.
    let mut json: serde_json::Value =
        serde_json::from_str(&expected.to_json(None).unwrap()).unwrap();
    json["next_media_id"] = 7u64.into();
    expected = Project::from_json(&serde_json::to_string(&json).unwrap(), None).unwrap();
    assert_eq!(applied, expected);
    expected.media.push(ready.clone());
    assert_eq!(app.root_project(), &expected);
    assert_eq!(app.state.selection, vec![target]);
    assert_eq!(app.doc.editor.undo_id(), Some(2));
    expected.validate_media_references().unwrap();
    app.execute(&ctx, Action::Undo);
    assert_eq!(app.root_project(), &applied);
    app.execute(&ctx, Action::Undo);
    assert_eq!(app.root_project(), &before);
    assert!(!app.doc.editor.can_undo());
    app.execute(&ctx, Action::Redo);
    assert_eq!(app.root_project(), &applied);
    app.execute(&ctx, Action::Redo);
    assert_eq!(app.root_project(), &expected);
    assert!(!app.doc.editor.can_redo());
    assert_eq!(library.load(&entry.id).unwrap(), loaded);
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    assert_eq!(std::fs::read(source).unwrap(), source_bytes);
    assert_eq!(std::fs::read(&ready.path).unwrap(), ready_bytes);
}

#[path = "entrypoints/history_handoff.rs"]
mod history_handoff;
