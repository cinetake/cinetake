use std::path::Path;

use ct_app::settings::{Settings, ThemeChoice};

use super::{entries, settings};

#[test]
fn relative_basename_save_works_without_changing_parent_cwd() {
    const CHILD_DIRECTORY: &str = "CT_APP_SETTINGS_SAVE_CHILD_DIRECTORY";
    if let Some(directory) = std::env::var_os(CHILD_DIRECTORY) {
        assert_eq!(
            std::env::current_dir().unwrap().canonicalize().unwrap(),
            Path::new(&directory)
        );
        let destination = Path::new("relative.json");
        settings(ThemeChoice::Dark).save_to(destination).unwrap();
        let replacement = settings(ThemeChoice::Light);
        replacement.save_to(destination).unwrap();
        assert_eq!(Settings::load_from(destination), Some(replacement));
        assert_eq!(entries(Path::new(".")), ["relative.json"]);
        return;
    }

    // Only the spawned test process changes directory; all paths are private.
    let directory = tempfile::tempdir().unwrap();
    let child_directory = directory.path().canonicalize().unwrap();
    let original_cwd = std::env::current_dir().unwrap();
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "relative::relative_basename_save_works_without_changing_parent_cwd",
            "--nocapture",
        ])
        .current_dir(&child_directory)
        .env(CHILD_DIRECTORY, &child_directory)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "isolated settings save failed: {}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(std::env::current_dir().unwrap(), original_cwd);
    assert_eq!(
        Settings::load_from(&directory.path().join("relative.json")),
        Some(settings(ThemeChoice::Light))
    );
    assert_eq!(entries(directory.path()), ["relative.json"]);
    directory.close().unwrap();
}
