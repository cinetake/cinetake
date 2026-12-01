//! Two running instances share one settings file. Every file lives in a private
//! temp folder, and no test applies another UI language (the translator is shared
//! by all tests).

use super::tests::settings;
use super::*;
use crate::preferences::Draft;
use crate::ui::annotations::{Category, presets};
use std::path::Path;
use std::time::Duration;

/// Settings with their folders inside `directory`, saved there.
fn shared_file(directory: &Path) -> PathBuf {
    let mut shared = settings();
    shared.paths.recordings = Some(directory.join("recordings"));
    shared.paths.media_cache = Some(directory.join("cache"));
    let path = directory.join("settings.json");
    shared.save_to(&path).unwrap();
    path
}

/// A running instance that loaded and saves the settings at `path`.
fn instance(ctx: &Context, path: &Path) -> EditorApp {
    let settings = Settings::load_from(path).unwrap();
    let mut app = EditorApp::new_without_playback(ctx, settings, None, None);
    // Set after construction, so the platform recovery folders stay untouched.
    app.settings_path = Some(path.to_owned());
    app
}

#[test]
fn applying_preferences_keeps_a_favorite_another_instance_saved() {
    let directory = tempfile::tempdir().unwrap();
    let path = shared_file(directory.path());
    let ctx = Context::default();
    let mut a = instance(&ctx, &path);
    let mut b = instance(&ctx, &path);
    let favorite = presets(Category::Shapes)[0].clone();
    b.settings.favorite_annotations.push(favorite.clone());
    b.save_settings();

    // A, unaware of B's favorite, changes its theme in the Preferences.
    let mut draft = Draft::from_settings(&a.settings);
    draft.theme = ThemeChoice::Light;
    a.state.preferences.draft = Some(draft);
    a.apply_preferences(&ctx);
    let until = Instant::now() + Duration::from_secs(20);
    while a.state.preferences.draft.is_some() {
        a.poll_preferences(&ctx);
        assert_eq!(a.state.preferences.error, None);
        assert!(Instant::now() < until, "the preferences worker must finish");
        std::thread::sleep(Duration::from_millis(5));
    }
    let file = Settings::load_from(&path).unwrap();
    assert_eq!(file.theme, ThemeChoice::Light);
    let favorites = std::slice::from_ref(&favorite);
    assert_eq!(
        file.favorite_annotations, favorites,
        "B's favorite stays saved"
    );
    assert_eq!(a.settings, file, "A takes the favorite over");

    // B's next save drops neither its favorite nor A's theme.
    b.settings.show_tools = false;
    b.save_settings();
    let file = Settings::load_from(&path).unwrap();
    assert_eq!(file.favorite_annotations, favorites);
    assert_eq!(b.settings.favorite_annotations, favorites);
    assert_eq!(file.theme, ThemeChoice::Light);
    assert!(!file.show_tools);
    assert_eq!(
        b.settings.theme,
        ThemeChoice::Dark,
        "B's window keeps the theme it applied"
    );
}

#[test]
fn another_instances_preferences_reach_the_file_but_not_this_window() {
    let directory = tempfile::tempdir().unwrap();
    let path = shared_file(directory.path());
    let ctx = Context::default();
    let mut a = instance(&ctx, &path);
    let mut b = instance(&ctx, &path);
    // B switches to Russian, a light theme and another cache folder (its window
    // would apply them; the shared test translator stays English).
    b.settings.language = Some(Language::Russian);
    b.settings.theme = ThemeChoice::Light;
    b.settings.paths.media_cache = Some(directory.path().join("other-cache"));
    b.save_settings();

    // A, in English, toggles its tools. Its language menu, theme and media cache
    // keep matching what its window applied.
    let cache = a.settings.media_cache_dir();
    a.settings.show_tools = false;
    a.save_settings();
    assert_eq!(a.settings.language, Some(Language::English));
    assert_eq!(a.settings.theme, ThemeChoice::Dark);
    assert_eq!(a.settings.media_cache_dir(), cache);
    let file = Settings::load_from(&path).unwrap();
    assert_eq!(
        file.language,
        Some(Language::Russian),
        "B's choice stays saved"
    );
    assert_eq!(file.theme, ThemeChoice::Light);
    assert_eq!(file.paths.media_cache, b.settings.paths.media_cache);
    assert!(!file.show_tools);

    // Later saves of A keep them, until A itself changes one of them.
    a.settings.show_properties = false;
    a.save_settings();
    let file = Settings::load_from(&path).unwrap();
    assert_eq!(file.language, Some(Language::Russian));
    assert_eq!(file.theme, ThemeChoice::Light);
    assert!(!file.show_properties);
    a.set_theme(&ctx, ThemeChoice::System);
    let file = Settings::load_from(&path).unwrap();
    assert_eq!(file.theme, ThemeChoice::System);
    assert_eq!(file.language, Some(Language::Russian));
    assert_eq!(a.settings.theme, ThemeChoice::System);
}
