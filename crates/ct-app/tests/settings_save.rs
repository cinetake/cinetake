//! Explicit settings paths must not consume unrelated neighboring files.

use std::path::Path;

use ct_app::settings::{Settings, ThemeChoice};
use ct_i18n::Language;

#[path = "settings_save/relative.rs"]
mod relative;

fn settings(theme: ThemeChoice) -> Settings {
    Settings {
        language: Some(Language::English),
        theme,
        ..Settings::default()
    }
}

fn entries(directory: &Path) -> Vec<String> {
    let mut entries: Vec<_> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    entries.sort();
    entries
}

#[test]
fn saving_preserves_an_existing_json_tmp_neighbor() {
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("settings.json");
    let neighbor = directory.path().join("settings.json.tmp");
    std::fs::write(&neighbor, b"unrelated neighbor bytes").unwrap();
    let settings = settings(ThemeChoice::Light);

    settings.save_to(&destination).unwrap();

    assert_eq!(Settings::load_from(&destination), Some(settings));
    assert!(
        neighbor.is_file(),
        "saving settings removed an unrelated neighboring file"
    );
    assert_eq!(
        std::fs::read(&neighbor).unwrap(),
        b"unrelated neighbor bytes"
    );
    assert_eq!(
        entries(directory.path()),
        ["settings.json", "settings.json.tmp"]
    );
    directory.close().unwrap();
}

#[test]
fn saving_creates_the_parent_and_replaces_only_the_requested_settings() {
    let directory = tempfile::tempdir().unwrap();
    let parent = directory.path().join("private").join("config");
    let destination = parent.join("settings.json");
    assert!(!parent.exists());
    let old = settings(ThemeChoice::Dark);
    old.save_to(&destination).unwrap();
    assert_eq!(Settings::load_from(&destination), Some(old));
    let replacement = settings(ThemeChoice::Light);

    replacement.save_to(&destination).unwrap();

    assert_eq!(Settings::load_from(&destination), Some(replacement.clone()));
    assert_eq!(
        std::fs::read_to_string(&destination).unwrap(),
        serde_json::to_string_pretty(&replacement).unwrap()
    );
    assert_eq!(entries(&parent), ["settings.json"]);
    directory.close().unwrap();
}

#[test]
fn failed_settings_publication_cleans_its_owned_staging() {
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("settings.json");
    std::fs::create_dir(&destination).unwrap();
    std::fs::write(destination.join("keep.txt"), b"existing directory content").unwrap();

    assert!(settings(ThemeChoice::Light).save_to(&destination).is_err());

    assert_eq!(
        std::fs::read(destination.join("keep.txt")).unwrap(),
        b"existing directory content"
    );
    assert_eq!(entries(directory.path()), ["settings.json"]);
    assert_eq!(entries(&destination), ["keep.txt"]);
    directory.close().unwrap();
}

#[test]
fn failed_settings_publication_preserves_an_existing_json_tmp_neighbor() {
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("settings.json");
    let neighbor = directory.path().join("settings.json.tmp");
    std::fs::create_dir(&destination).unwrap();
    std::fs::write(&neighbor, b"unrelated neighbor bytes").unwrap();

    assert!(settings(ThemeChoice::Light).save_to(&destination).is_err());

    assert!(destination.is_dir());
    assert_eq!(
        std::fs::read(&neighbor).unwrap(),
        b"unrelated neighbor bytes"
    );
    assert_eq!(
        entries(directory.path()),
        ["settings.json", "settings.json.tmp"]
    );
    assert!(entries(&destination).is_empty());
    directory.close().unwrap();
}
