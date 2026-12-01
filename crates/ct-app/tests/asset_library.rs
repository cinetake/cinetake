//! Reusable assets own their dependencies and never overwrite project media.

use ct_app::asset_library::{AssetKind, AssetLibrary, LibraryError};
use ct_model::{Clip, ClipSource, MediaId, MediaInfo, MediaItem, Project, Time};

fn directory() -> tempfile::TempDir {
    // Atomically create a fresh owned directory; a reused process ID must never
    // adopt an earlier run's assets. The guard also cleans up on test failure.
    tempfile::Builder::new()
        .prefix("ct-assets-")
        .tempdir()
        .unwrap()
}

fn sample(root: &std::path::Path) -> Project {
    let mut project = Project::default();
    let path = root.join("source with spaces.mp4");
    std::fs::write(&path, b"independent media fixture").unwrap();
    let cursor = root.join("keys.ctcursor");
    std::fs::write(&cursor, b"independent cursor fixture").unwrap();
    project.media.push(MediaItem {
        id: MediaId(1),
        path,
        cursor: Some(cursor),
        name: "source".into(),
        info: MediaInfo {
            duration: Time::from_seconds(2.0),
            container: "fixture".into(),
            video: vec![],
            audio: vec![],
            file_size: 25,
            is_still_image: false,
        },
        provenance: None,
    });
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Media {
                    media: MediaId(1),
                    video_stream: Some(0),
                    audio_stream: None,
                },
                Time::ZERO,
                Some(Time::from_seconds(2.0)),
            ),
        )
        .unwrap();
    project
}

#[test]
fn saves_self_contained_assets_and_reopens_them_in_another_session() {
    let directory = directory();
    let root = directory.path();
    let project = sample(root);
    let library = AssetLibrary::new(root.join("library"));
    let entry = library
        .save("Вступление – Intro", AssetKind::Composition, &project)
        .unwrap();
    std::fs::remove_file(&project.media[0].path).unwrap();
    std::fs::remove_file(project.media[0].cursor.as_ref().unwrap()).unwrap();
    let reopened = AssetLibrary::new(library.root().to_owned());
    assert_eq!(reopened.scan().unwrap().entries.len(), 1);
    let loaded = reopened.load(&entry.id).unwrap();
    assert_eq!(
        std::fs::read(&loaded.media[0].path).unwrap(),
        b"independent media fixture"
    );
    assert_eq!(
        std::fs::read(loaded.media[0].cursor.as_ref().unwrap()).unwrap(),
        b"independent cursor fixture"
    );
    assert!(loaded.media[0].path.starts_with(library.root()));
    let text =
        std::fs::read_to_string(library.root().join(&entry.id).join("project.ctproj")).unwrap();
    assert!(!text.contains("source with spaces"));
    assert!(text.contains("assets/"), "portable separators");
    directory.close().unwrap();
}

#[test]
fn templates_preserve_the_whole_project_and_support_blank_starters() {
    use ct_app::asset_library::selection;
    let directory = directory();
    let root = directory.path();
    let mut project = sample(root);
    project.settings.canvas = [1080, 1920];
    project.timeline.tracks[0].clips.clear();
    // Unused media are intentional placeholders in a project template.
    let captured = selection::capture(&project, &[], AssetKind::Template).unwrap();
    assert_eq!(captured, project);
    let library = AssetLibrary::new(root.join("library"));
    let entry = library
        .save("Portrait starter", AssetKind::Template, &captured)
        .unwrap();
    let mut first = library.load(&entry.id).unwrap();
    let second = library.load(&entry.id).unwrap();
    first.settings.canvas = [1920, 1080];
    assert_eq!(second.settings.canvas, [1080, 1920]);
    assert_eq!(second.media.len(), 1);
    assert!(second.media[0].path.is_file());
    let manifest: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(library.root().join(&entry.id).join("manifest.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(manifest["version"], 2);
    let empty = library
        .save("Empty starter", AssetKind::Template, &Project::default())
        .unwrap();
    assert_eq!(library.load(&empty.id).unwrap(), Project::default());
    directory.close().unwrap();
}

#[test]
fn conflicting_names_and_missing_files_do_not_publish_partial_assets() {
    let directory = directory();
    let root = directory.path();
    let project = sample(root);
    let library = AssetLibrary::new(root.join("library"));
    library
        .save("Intro", AssetKind::Composition, &project)
        .unwrap();
    assert!(matches!(
        library.save("intro", AssetKind::Composition, &project),
        Err(LibraryError::DuplicateName)
    ));
    std::fs::remove_file(&project.media[0].path).unwrap();
    assert!(matches!(
        library.save("Missing", AssetKind::Composition, &project),
        Err(LibraryError::MissingFile(_))
    ));
    assert_eq!(library.scan().unwrap().entries.len(), 1);
    assert_eq!(std::fs::read_dir(library.root()).unwrap().count(), 1);
    directory.close().unwrap();
}

#[test]
fn invalid_theme_is_rejected_before_publishing_a_template() {
    let directory = directory();
    let root = directory.path();
    let library = AssetLibrary::new(root.join("library"));
    let mut project = Project::default();
    project.theme = Some(ct_model::project_theme::ProjectTheme {
        font: String::new(),
        ..Default::default()
    });
    assert!(matches!(
        library.save("Invalid theme", AssetKind::Template, &project),
        Err(LibraryError::InvalidAsset)
    ));
    assert!(library.scan().unwrap().entries.is_empty());
    directory.close().unwrap();
}

#[test]
fn removal_from_the_library_keeps_files_referenced_by_projects() {
    let directory = directory();
    let root = directory.path();
    let library = AssetLibrary::new(root.join("library"));
    let entry = library
        .save("Intro", AssetKind::Composition, &sample(root))
        .unwrap();
    let inserted = library.load(&entry.id).unwrap();
    library.archive(&entry.id).unwrap();
    assert!(library.scan().unwrap().entries.is_empty());
    assert!(inserted.media[0].path.is_file());
    directory.close().unwrap();
}

#[test]
fn malformed_newer_and_escaping_assets_are_recoverable_errors() {
    let directory = directory();
    let root = directory.path();
    let library = AssetLibrary::new(root.join("library"));
    let entry = library
        .save("Intro", AssetKind::Composition, &sample(root))
        .unwrap();
    assert!(library.load("../outside").is_err());
    let dir = library.root().join(&entry.id);
    let mut project = Project::load(&dir.join("project.ctproj")).unwrap();
    project.media[0].path = "../outside.mp4".into();
    std::fs::write(dir.join("project.ctproj"), project.to_json(None).unwrap()).unwrap();
    assert!(matches!(
        library.load(&entry.id),
        Err(LibraryError::InvalidAsset)
    ));
    std::fs::write(
        dir.join("manifest.json"),
        "{\"version\":999,\"name\":\"Future\",\"kind\":\"Composition\"}",
    )
    .unwrap();
    assert!(matches!(
        library.load(&entry.id),
        Err(LibraryError::NewerVersion)
    ));
    std::fs::write(dir.join("manifest.json"), "not JSON").unwrap();
    let scan = library.scan().unwrap();
    assert!(scan.entries.is_empty());
    assert_eq!(scan.invalid, 1);
    directory.close().unwrap();
}

#[test]
fn rename_changes_only_the_label_and_unicode_names_are_safe() {
    let directory = directory();
    let root = directory.path();
    let library = AssetLibrary::new(root.join("library"));
    let entry = library
        .save("Intro", AssetKind::Composition, &sample(root))
        .unwrap();
    library
        .rename(&entry.id, "CON / Beispiel / пример")
        .unwrap();
    let entries = library.scan().unwrap().entries;
    assert_eq!(entries[0].id, entry.id);
    assert_eq!(entries[0].name, "CON / Beispiel / пример");
    assert!(matches!(
        library.rename(&entry.id, "  "),
        Err(LibraryError::InvalidName)
    ));
    directory.close().unwrap();
}

#[test]
fn cancelled_save_leaves_no_entry_or_dependency_directory() {
    let directory = directory();
    let root = directory.path();
    let library = AssetLibrary::new(root.join("library"));
    let project = sample(root);
    let cancelled = std::sync::atomic::AtomicBool::new(true);
    assert!(matches!(
        library.save_cancellable("Cancelled", AssetKind::Composition, &project, &cancelled),
        Err(LibraryError::Cancelled)
    ));
    assert!(library.scan().unwrap().entries.is_empty());
    assert_eq!(std::fs::read_dir(library.root()).unwrap().count(), 0);
    directory.close().unwrap();
}

#[test]
fn invalid_media_references_and_mislabelled_presets_are_rejected() {
    let directory = directory();
    let root = directory.path();
    let library = AssetLibrary::new(root.join("library"));
    let mut project = sample(root);
    let entry = library
        .save("Valid", AssetKind::Composition, &project)
        .unwrap();
    project.media.clear();
    assert!(matches!(
        library.save("Dangling", AssetKind::Composition, &project),
        Err(LibraryError::InvalidAsset)
    ));
    std::fs::write(
        library.root().join(&entry.id).join("project.ctproj"),
        project.to_json(None).unwrap(),
    )
    .unwrap();
    assert!(matches!(
        library.load(&entry.id),
        Err(LibraryError::InvalidAsset)
    ));
    let project = sample(root);
    assert!(matches!(
        library.save("Wrong kind", AssetKind::Effects, &project),
        Err(LibraryError::InvalidAsset)
    ));
    directory.close().unwrap();
}
