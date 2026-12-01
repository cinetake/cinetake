//! Files named on the command line, as the shell passes an associated `.scenepkg`.
use super::*;

fn app() -> (EditorApp, Context) {
    let ctx = Context::default();
    let settings = Settings {
        language: Some(ct_i18n::Language::English),
        ..Default::default()
    };
    let app = EditorApp::new_without_playback(&ctx, settings, None, None);
    (app, ctx)
}

fn package() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("src/scene_package/project/testdata/examples/packages/project-cut.scenepkg")
}

#[test]
fn a_launch_package_waits_for_a_dialog_then_opens_the_import_window() {
    let (mut app, ctx) = app();
    let package = package();
    assert!(package.is_file(), "{package:?}");
    app.open_launch_files(vec![package.clone()]);

    // A dialog owns the window: the package waits instead of being lost.
    app.state.show_about = true;
    app.handle_dropped_files(&ctx);
    assert_eq!(app.project_import.open_package(), None);
    assert_eq!(app.launch_files, std::slice::from_ref(&package));

    app.state.show_about = false;
    app.handle_dropped_files(&ctx);
    assert!(app.launch_files.is_empty(), "taken once");
    if crate::scene_package::project::enabled() {
        assert_eq!(app.project_import.open_package(), Some(package.as_path()));
    } else {
        // Without a confined decoder the package is left to the ordinary import,
        // exactly like a drop on the window.
        assert_eq!(app.project_import.open_package(), None);
    }
    crate::scene_package::project::close(&mut app);

    // Nothing is taken twice.
    app.handle_dropped_files(&ctx);
    assert_eq!(app.project_import.open_package(), None);
}

#[test]
fn a_launch_media_file_is_imported_like_a_drop() {
    let (mut app, ctx) = app();
    let directory = tempfile::tempdir().unwrap();
    let clip = directory.path().join("clip.wav");
    std::fs::write(&clip, b"not decodable").unwrap();
    app.open_launch_files(vec![clip]);
    app.handle_dropped_files(&ctx);
    assert!(app.launch_files.is_empty());
    assert_eq!(app.project_import.open_package(), None);
    assert!(
        app.media
            .entries()
            .iter()
            .any(|entry| entry.path.ends_with("clip.wav")),
        "the file is probed as media"
    );
}
