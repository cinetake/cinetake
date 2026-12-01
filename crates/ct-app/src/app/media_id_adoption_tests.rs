//! Actual application adoption and reusable-library boundary acceptance.
use super::*;
use crate::asset_library::selection::id_tests::{assert_inserted, asset, loaded_target, media, ms};
use crate::asset_library::{AssetEntry, AssetKind, AssetLibrary};
use std::collections::BTreeSet;
use std::path::Path;

fn bmp(path: &Path, rgb: [u8; 3]) -> Vec<u8> {
    // Two 4-pixel BGR rows: no row padding is needed at this width.
    let mut bytes = vec![0u8; 78];
    bytes[..2].copy_from_slice(b"BM");
    bytes[2..6].copy_from_slice(&78u32.to_le_bytes());
    bytes[10..14].copy_from_slice(&54u32.to_le_bytes());
    bytes[14..18].copy_from_slice(&40u32.to_le_bytes());
    bytes[18..22].copy_from_slice(&4i32.to_le_bytes());
    bytes[22..26].copy_from_slice(&2i32.to_le_bytes());
    bytes[26..28].copy_from_slice(&1u16.to_le_bytes());
    bytes[28..30].copy_from_slice(&24u16.to_le_bytes());
    bytes[34..38].copy_from_slice(&24u32.to_le_bytes());
    for pixel in bytes[54..].as_chunks_mut::<3>().0 {
        pixel.copy_from_slice(&[rgb[2], rgb[1], rgb[0]]);
    }
    std::fs::write(path, &bytes).unwrap();
    bytes
}

struct OwnedAsset {
    library: AssetLibrary,
    entry: AssetEntry,
    loaded: Project,
    original: Project,
    bytes: Vec<(PathBuf, Vec<u8>)>,
}

impl OwnedAsset {
    fn new(root: &Path) -> Self {
        let original = asset(root);
        let bytes = original
            .media
            .iter()
            .zip([[252, 0, 0], [255, 255, 255]])
            .map(|(item, color)| (item.path.clone(), bmp(&item.path, color)))
            .collect();
        let library = AssetLibrary::new(root.join("owned-library"));
        let entry = library
            .save("Generated nested asset", AssetKind::Composition, &original)
            .unwrap();
        let loaded = library.load(&entry.id).unwrap();
        Self {
            library,
            entry,
            loaded,
            original,
            bytes,
        }
    }

    fn install(&self, app: &mut EditorApp, root: &Path) {
        app.state.library.root = Some(root.join("owned-library"));
    }

    fn assert_unchanged(&self) {
        assert_eq!(self.library.load(&self.entry.id).unwrap(), self.loaded);
        for (path, bytes) in &self.bytes {
            assert_eq!(std::fs::read(path).unwrap(), *bytes);
        }
        assert_eq!(self.original.media.len(), 2);
        assert_eq!(self.original.media[0].id, MediaId(11));
        assert_eq!(self.original.media[1].id, MediaId(12));
    }
}

fn open(app: &mut EditorApp, root: &Path, project: &Project) -> (PathBuf, Vec<u8>) {
    let path = root.join("receiving.ctproj");
    let bytes = project.to_json(None).unwrap().into_bytes();
    std::fs::write(&path, &bytes).unwrap();
    let doc = Document::open(&path).unwrap();
    assert_eq!(doc.root_project(), project);
    app.load_document(doc);
    assert_eq!(app.doc.root_project(), project);
    assert!(!app.doc.editor.can_undo());
    (path, bytes)
}

#[test]
fn actual_asset_apply_then_ready_adoption_keeps_the_pending_library_owner() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let owned = tempfile::tempdir().unwrap();
    let fixture = OwnedAsset::new(owned.path());
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, tests::settings(), None, None);
    let before = loaded_target(owned.path(), &[5], 0, false);
    let (path, bytes) = open(&mut app, owned.path(), &before);
    fixture.install(&mut app, owned.path());
    let pending = app.media.reserve_id(app.doc.root_project());
    assert_eq!(
        pending,
        MediaId(6),
        "ordinary pending numbering remains unchanged"
    );
    assert!(app.media.get(pending).is_none());
    assert!(app.doc.root_project().media(pending).is_none());
    app.state.playhead = ms(2000);
    ui::library::apply_entry(&mut app, &fixture.entry, Some((0, ms(2000))), None);
    assert_eq!(app.state.selection.len(), 1);
    let wrapper = app.state.selection[0];
    let inserted = app.doc.root_project().clone();
    assert_eq!(app.doc.editor.undo_id(), Some(1));
    let ready = media(pending.0, owned.path().join("later-ready.bmp"));
    let ready_bytes = bmp(&ready.path, [0, 252, 0]);
    app.media.push_ready(ready.clone());
    app.adopt_imported_media();
    assert_eq!(
        app.doc.root_project().media(pending),
        Some(&ready),
        "actual ready adoption must retain the pending owner rather than discard it behind an asset ID"
    );
    assert_inserted(
        &inserted,
        &before,
        &fixture.loaded,
        wrapper,
        &[MediaId(5), pending],
    );
    let mut expected = inserted.clone();
    expected.media.push(ready.clone());
    assert_eq!(app.doc.root_project(), &expected);
    assert_eq!(app.doc.editor.undo_id(), Some(2));
    let unique: BTreeSet<_> = expected.media.iter().map(|item| item.id).collect();
    assert_eq!(unique.len(), expected.media.len());
    expected.validate_media_references().unwrap();
    app.execute(&ctx, Action::Undo);
    assert_eq!(app.doc.root_project(), &inserted);
    app.execute(&ctx, Action::Undo);
    assert_eq!(app.doc.root_project(), &before);
    assert!(!app.doc.editor.can_undo());
    app.execute(&ctx, Action::Redo);
    assert_eq!(app.doc.root_project(), &inserted);
    app.execute(&ctx, Action::Redo);
    assert_eq!(app.doc.root_project(), &expected);
    assert!(!app.doc.editor.can_redo());
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    assert_eq!(std::fs::read(&ready.path).unwrap(), ready_bytes);
    fixture.assert_unchanged();
}

#[test]
fn paste_then_real_probe_adoption_keeps_both_files_through_history_and_reopen() {
    let owned = tempfile::tempdir().unwrap();
    let queued = owned.path().join("queued.bmp");
    let copied = owned.path().join("copied.bmp");
    bmp(&queued, [20, 100, 200]);
    bmp(&copied, [210, 10, 50]);
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, tests::settings(), None, None);
    app.import_files(vec![queued.clone()]);
    let pending = app.media.entries()[0].id;
    // The clipboard was captured on a branch where this number identified
    // another file. The real probe is queued and has yet to publish its entry.
    let mut source = Project::default();
    source.media.push(media(pending.0, copied.clone()));
    let id = source
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(1000),
                ClipSource::Media {
                    media: pending,
                    video_stream: Some(0),
                    audio_stream: None,
                },
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut content = source.timeline.copy_clips(&[id]);
    content.retain_media(&source).unwrap();
    app.remember_clipboard(content);
    let before = app.root_project().clone();
    app.execute(&ctx, Action::Paste);
    let pasted = app.root_project().clone();
    let copy_id = pasted
        .timeline
        .clip(app.state.selection[0])
        .unwrap()
        .source
        .media_id()
        .unwrap();
    assert_ne!(copy_id, pending);
    assert_eq!(pasted.media(copy_id).unwrap().path, copied);
    entrypoints::settled_picture(&mut app, &ctx, pending);
    app.adopt_imported_media();
    let after = app.root_project().clone();
    assert_eq!(after.media(pending).unwrap().path, queued);
    assert_eq!(after.media.len(), 2);
    app.execute(&ctx, Action::Undo);
    assert_eq!(app.root_project(), &pasted);
    app.execute(&ctx, Action::Undo);
    assert_eq!(app.root_project(), &before);
    app.execute(&ctx, Action::Redo);
    app.execute(&ctx, Action::Redo);
    let path = owned.path().join("restored.ctproj");
    app.doc.save_as(&path).unwrap();
    let saved = Project::load(&path).unwrap();
    assert_eq!(saved.timeline, after.timeline);
    assert_eq!(saved.media, after.media);
}

#[test]
fn actual_focused_asset_apply_reserves_root_missing_ids_and_rolls_back_overlap() {
    if crate::isolated_ui_test::run() {
        return;
    }
    let owned = tempfile::tempdir().unwrap();
    let fixture = OwnedAsset::new(owned.path());
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, tests::settings(), None, None);
    let before = loaded_target(owned.path(), &[], 0, true);
    let group = before.timeline.tracks[1].clips[0].id;
    let outside = before.timeline.tracks[0].clips[0].clone();
    assert_eq!(outside.source.media_id(), Some(MediaId(1)));
    let (path, bytes) = open(&mut app, owned.path(), &before);
    fixture.install(&mut app, owned.path());
    ui::groups::navigate(&mut app, vec![group]);
    assert_eq!(app.doc.editor.path(), &[group]);
    let local_before = app.project().clone();
    assert_eq!(
        local_before.timeline.tracks[0].clips[0]
            .effects
            .matte
            .unwrap()
            .source,
        ct_model::matte::MatteSource::Media(MediaId(2))
    );
    ui::library::apply_entry(&mut app, &fixture.entry, Some((0, ms(2000))), None);
    assert_eq!(app.state.selection.len(), 1);
    let wrapper = app.state.selection[0];
    assert_inserted(
        app.project(),
        &local_before,
        &fixture.loaded,
        wrapper,
        &[MediaId(1), MediaId(2)],
    );
    assert!(app.root_project().media(MediaId(1)).is_none());
    assert!(app.root_project().media(MediaId(2)).is_none());
    assert!(app.root_project().validate_media_references().is_err());
    assert_eq!(app.root_project().timeline.clip(outside.id), Some(&outside));
    let after = app.root_project().clone();
    let revision = app.doc.editor.revision();
    let selection = app.state.selection.clone();
    assert_eq!(app.doc.editor.undo_id(), Some(1));
    ui::library::apply_entry(&mut app, &fixture.entry, Some((0, Time::ZERO)), None);
    assert_eq!(
        app.root_project(),
        &after,
        "late overlap must keep the full root and both media owners"
    );
    assert_eq!(app.doc.editor.revision(), revision);
    assert_eq!(app.state.selection, selection);
    assert_eq!(app.doc.editor.undo_id(), Some(1));
    assert!(!app.doc.editor.can_redo());
    app.execute(&ctx, Action::Undo);
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.path(), &[group]);
    assert!(!app.doc.editor.can_undo());
    app.execute(&ctx, Action::Redo);
    assert_eq!(app.root_project(), &after);
    assert_eq!(app.doc.editor.path(), &[group]);
    assert!(!app.doc.editor.can_redo());
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    fixture.assert_unchanged();
}

#[path = "media_id_adoption_tests/entrypoints.rs"]
mod entrypoints;
