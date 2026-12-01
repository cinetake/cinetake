//! Generated package -> ordinary import/Undo -> embedded save/reopen -> frame.
use std::io::{Cursor, Write};

use ct_app::{EditorApp, document::Document, lottie_artwork, settings::Settings};
use ct_model::{ClipSource, Project, Time};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

const MANIFEST: &[u8] = br#"{"version":"2","animations":[{"id":"vector"}]}"#;
const VECTOR: &[u8] = br#"{"v":"5.12.2","fr":10,"ip":0,"op":20,"w":64,"h":48,"assets":[],"layers":[{"ty":4,"ip":0,"op":20,"st":0,"sr":1,"ddd":0,"ks":{"p":{"a":0,"k":[0,0,0]},"a":{"a":0,"k":[0,0,0]},"s":{"a":0,"k":[100,100,100]},"r":{"a":0,"k":0},"o":{"a":0,"k":100}},"shapes":[{"ty":"rc","p":{"a":0,"k":[16,16]},"s":{"a":0,"k":[16,16]},"r":{"a":0,"k":0}},{"ty":"fl","c":{"a":0,"k":[1,0,0,1]},"o":{"a":0,"k":100},"r":1}]}]}"#;

fn package(manifest: &[u8], animation: &[u8]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, data) in [("manifest.json", manifest), ("a/vector.json", animation)] {
        writer.start_file(name, options).unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}
fn app(ctx: &egui::Context, project: Project) -> EditorApp {
    let mut app = EditorApp::new_without_playback(
        ctx,
        Settings {
            language: Some(ct_i18n::Language::English),
            ..Settings::default()
        },
        None,
        None,
    );
    app.doc = Document::new(project, None);
    app
}

#[test]
fn package_import_is_one_undo_matches_json_and_survives_source_removal_with_literal_pixels() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("single-vector.lottie");
    let json_source = directory.path().join("single-vector.json");
    let input = package(MANIFEST, VECTOR);
    std::fs::write(&source, &input).unwrap();
    let mut meta_vector: serde_json::Value = serde_json::from_slice(VECTOR).unwrap();
    meta_vector.as_object_mut().unwrap().insert(
        "meta".into(),
        serde_json::json!({"license":"retain original package metadata"}),
    );
    let meta_vector = serde_json::to_vec(&meta_vector).unwrap();
    std::fs::write(&json_source, &meta_vector).unwrap();
    let ctx = egui::Context::default();
    let mut project = Project::default();
    project.settings.canvas = [64, 48];
    project.settings.background = [0, 0, 0, 255];
    let mut app = app(&ctx, project.clone());
    let rejected = directory.path().join("metadata-preserved.lottie");
    let metadata_input = package(MANIFEST, &meta_vector);
    std::fs::write(&rejected, &metadata_input).unwrap();
    assert!(lottie_artwork::import_file(&mut app, &rejected).is_none());
    assert_eq!(app.root_project(), &project);
    assert!(!app.doc.editor.can_undo());
    assert_eq!(std::fs::read(&rejected).unwrap(), metadata_input);
    let id = lottie_artwork::import_file(&mut app, &source).unwrap();
    assert_eq!(app.state.selection, vec![id]);
    assert!(app.root_project().media.is_empty());
    let clip = app.project().timeline.clip(id).unwrap();
    assert_eq!(clip.duration, Time::from_seconds(2.0));
    assert_eq!(clip.source_len, Some(clip.duration));
    let ClipSource::Lottie(artwork) = &clip.source else {
        panic!("ordinary embedded Lottie clip")
    };
    assert_eq!(artwork.name, "single-vector");
    assert_eq!(
        **artwork,
        ct_draw::lottie_import::parse_lottie("single-vector", VECTOR).unwrap()
    );
    let imported = app.root_project().clone();
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &project);
    assert!(
        !app.doc.editor.can_undo(),
        "one ordinary insertion transaction"
    );
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &imported);
    let mut json_app = self::app(&ctx, project);
    lottie_artwork::import_file(&mut json_app, &json_source).unwrap();
    assert_eq!(
        json_app.root_project(),
        &imported,
        "old JSON/meta route retains its existing geometry normalization"
    );
    assert_eq!(std::fs::read(&json_source).unwrap(), meta_vector);
    assert_eq!(std::fs::read(&source).unwrap(), input);
    let saved = directory.path().join("embedded-package.ctproj");
    app.doc.save_as(&saved).unwrap();
    std::fs::remove_file(&source).unwrap();
    std::fs::remove_file(&json_source).unwrap();
    let reopened = Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &imported);
    assert_eq!(reopened.root_project().required_version(), 22);
    let gpu = ct_render::headless_device().unwrap();
    let pixels = ct_engine::export::render_frame(
        reopened.root_project(),
        Time::from_millis(500),
        [64, 48],
        Some(&gpu),
    )
    .unwrap();
    let center = (16 * 64 + 16) * 4;
    let outside = (2 * 64 + 2) * 4;
    assert_eq!(&pixels[center..center + 4], &[255, 0, 0, 255]);
    assert_eq!(&pixels[outside..outside + 4], &[0, 0, 0, 255]);
}
