//! Post-asset ownership must survive Undo before the next normal player sync.
use super::*;

fn asset_undo_import_redo(kind: AssetKind) {
    let owned = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, tests::settings(), None, None);
    let (library, entry, loaded, original_sources) = if kind == AssetKind::Composition {
        let fixture = OwnedAsset::new(owned.path());
        (
            fixture.library,
            fixture.entry,
            fixture.loaded,
            fixture.bytes,
        )
    } else {
        let source = owned.path().join("effect-matte.bmp");
        let bytes = bmp(&source, [255, 255, 255]);
        let mut asset = Project::default();
        asset.media.push(media(11, source.clone()));
        let mut clip = Clip::new(
            Time::ZERO,
            ms(1000),
            ClipSource::Color([255; 4]),
            Time::ZERO,
            None,
        );
        clip.effects.matte = Some(ct_model::matte::Matte {
            source: ct_model::matte::MatteSource::Media(MediaId(11)),
            mode: ct_model::matte::MatteMode::Luma,
        });
        asset.timeline.insert_clip(0, clip).unwrap();
        let library = AssetLibrary::new(owned.path().join("owned-library"));
        let entry = library
            .save("Generated history matte", AssetKind::Effects, &asset)
            .unwrap();
        let loaded = library.load(&entry.id).unwrap();
        (library, entry, loaded, vec![(source, bytes)])
    };
    let before = loaded_target(owned.path(), &[5], 0, false);
    let target = before.timeline.tracks[0].clips[0].id;
    let (project_path, project_bytes) = open(&mut app, owned.path(), &before);
    app.state.library.root = Some(owned.path().join("owned-library"));
    app.state.selection = vec![target];
    match kind {
        AssetKind::Composition => {
            ui::library::apply_entry(&mut app, &entry, Some((0, ms(2000))), None)
        }
        AssetKind::Effects => ui::library::apply_entry(&mut app, &entry, None, Some(target)),
        AssetKind::Template => unreachable!("this fixture never replaces documents"),
    }
    let applied = app.root_project().clone();
    let asset_ids: Vec<_> = applied.media[before.media.len()..]
        .iter()
        .map(|item| item.id)
        .collect();
    let expected_ids = if kind == AssetKind::Composition {
        vec![MediaId(6), MediaId(7)]
    } else {
        vec![MediaId(6)]
    };
    assert_eq!(asset_ids, expected_ids);
    assert_eq!(app.doc.editor.undo_id(), Some(1));
    assert!(!app.doc.editor.can_redo());
    // Crucially no sync_player/show/media.sync observes the applied root before Undo.
    app.execute(&ctx, Action::Undo);
    assert_eq!(app.root_project(), &before);
    assert!(app.doc.editor.can_redo());
    assert!(!app.doc.editor.can_undo());
    let pending_path = owned.path().join("pending-between-undo-redo.bmp");
    let pending_bytes = bmp(&pending_path, [0, 252, 0]);
    app.import_files(vec![pending_path.clone()]);
    let pending_entry = app
        .media
        .entries()
        .iter()
        .find(|item| item.path == pending_path)
        .unwrap();
    let pending_id = pending_entry.id;
    let pending_generation = pending_entry.generation();
    assert_eq!(app.root_project(), &before);
    assert!(
        app.doc.editor.can_redo(),
        "queuing an import is not an undoable model edit"
    );
    // Real Redo sync must not retire the still-pending import for a returned asset row.
    app.execute(&ctx, Action::Redo);
    assert_eq!(app.root_project(), &applied);
    assert_eq!(app.doc.editor.undo_id(), Some(1));
    assert_eq!(
        app.media.get(pending_id).unwrap().path,
        pending_path,
        "Redo replaced the pending import because successful asset IDs were never handed back"
    );
    assert_eq!(
        app.media.get(pending_id).unwrap().generation(),
        pending_generation
    );
    assert!(!asset_ids.contains(&pending_id));
    assert_ne!(pending_id, MediaId(0));
    settled_picture(&mut app, &ctx, pending_id);
    app.adopt_imported_media();
    let actual = app.root_project().media(pending_id).unwrap().clone();
    assert_eq!(actual.path, pending_path);
    assert_eq!(
        (actual.info.video[0].width, actual.info.video[0].height),
        (4, 2)
    );
    assert!(actual.info.audio.is_empty());
    let mut expected = applied.clone();
    expected.media.push(actual);
    assert_eq!(app.root_project(), &expected);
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
    assert_eq!(std::fs::read(project_path).unwrap(), project_bytes);
    assert_eq!(std::fs::read(pending_path).unwrap(), pending_bytes);
    for (path, bytes) in original_sources {
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
}

#[test]
fn composition_undo_import_redo_keeps_pending_owner_before_player_sync() {
    if crate::isolated_ui_test::run() {
        return;
    }
    asset_undo_import_redo(AssetKind::Composition);
}

#[test]
fn effects_undo_import_redo_keeps_pending_owner_before_player_sync() {
    if crate::isolated_ui_test::run() {
        return;
    }
    asset_undo_import_redo(AssetKind::Effects);
}
