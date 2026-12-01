//! Paths a project file cannot store (Windows names with an unpaired surrogate)
//! never enter the project, although the decoder can read such files.
use super::*;
use crate::media_library::EntryStatus;
use std::os::windows::ffi::OsStringExt;
use std::path::Path;
use std::time::Duration;

fn bmp(path: &Path) {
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
    bytes[54..].fill(200);
    std::fs::write(path, bytes).unwrap();
}

/// A readable picture next to `plain`, under a name that is not Unicode.
fn unstorable_copy(plain: &Path) -> PathBuf {
    let name: Vec<u16> = [0xD800].into_iter().chain("a.bmp".encode_utf16()).collect();
    let path = plain.with_file_name(std::ffi::OsString::from_wide(&name));
    assert!(path.to_str().is_none(), "fixture name must not be Unicode");
    std::fs::copy(plain, &path).unwrap();
    assert!(ct_media::probe(&path).is_ok(), "the decoder reads the file");
    path
}

#[test]
fn importing_an_unstorable_name_fails_and_the_project_stays_saveable() {
    let directory = tempfile::tempdir().unwrap();
    let plain = directory.path().join("plain.bmp");
    bmp(&plain);
    let refused = unstorable_copy(&plain);
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, tests::settings(), None, None);
    app.import_files(vec![refused.clone(), plain.clone()]);
    let deadline = Instant::now() + Duration::from_secs(20);
    while app.media.is_busy() || app.media.is_settling() {
        app.media.poll(&ctx);
        assert!(Instant::now() < deadline, "the import must settle");
        std::thread::sleep(Duration::from_millis(2));
    }
    app.adopt_imported_media();
    let entry = app.media.entries().iter().find(|e| e.path == refused);
    assert_eq!(
        entry.unwrap().status,
        EntryStatus::Failed(ct_i18n::tr("media-path-unstorable"))
    );
    let media: Vec<_> = app.root_project().media.iter().map(|m| &m.path).collect();
    assert_eq!(media, [&plain]);
    let saved = directory.path().join("saved.ctproj");
    app.doc.save_as(&saved).unwrap();
    assert_eq!(
        Project::load(&saved).unwrap().media,
        app.root_project().media
    );
}

#[test]
fn replacing_or_relinking_to_an_unstorable_name_is_refused() {
    let directory = tempfile::tempdir().unwrap();
    let plain = directory.path().join("plain.bmp");
    bmp(&plain);
    let refused = unstorable_copy(&plain);
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, tests::settings(), None, None);
    let id = app.media.reserve_id(app.doc.root_project());
    let info = ct_media::probe(&plain).unwrap();
    app.edit_root("Generated source", |project| {
        project.media.push(MediaItem {
            id,
            path: plain.clone(),
            name: "plain.bmp".into(),
            info,
            cursor: None,
            provenance: None,
        });
        Ok(())
    })
    .unwrap();
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    crate::media_replace::begin(&ctx, &mut app, id, refused);
    assert!(!app.state.media_replace.is_open(), "no replacement dialog");
    let notice = app.state.notice.take().expect("a notice");
    assert!(notice.is_error);
    assert_eq!(notice.text, ct_i18n::tr("media-path-unstorable"));
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
}

#[test]
fn an_image_sequence_copy_into_an_unstorable_folder_is_refused() {
    let directory = tempfile::tempdir().unwrap();
    let shots = directory.path().join("shots");
    std::fs::create_dir(&shots).unwrap();
    for number in 1..=2 {
        bmp(&shots.join(format!("shot{number}.bmp")));
    }
    let name: Vec<u16> = [0xD800].into_iter().chain("out".encode_utf16()).collect();
    let output = directory.path().join(std::ffi::OsString::from_wide(&name));
    let ctx = Context::default();
    let mut app = EditorApp::new_without_playback(&ctx, tests::settings(), None, None);
    crate::image_sequence_import::open(&mut app);
    let plan = ct_media::image_sequence::discover(&shots.join("shot1.bmp")).unwrap();
    let draft = app.state.image_sequence.draft.as_mut().unwrap();
    draft.first = shots.join("shot1.bmp");
    draft.name = "shots".into();
    draft.plan = Some(plan);
    draft.output_dir = output.clone();
    assert!(draft.valid());
    crate::image_sequence_import::start(&ctx, &mut app);
    assert!(!app.state.image_sequence.is_busy(), "no copy is written");
    assert_eq!(
        app.state.image_sequence.draft.as_ref().unwrap().error,
        Some(ct_i18n::tr("media-path-unstorable"))
    );
    assert!(!output.exists());
    assert!(app.root_project().media.is_empty());
}
