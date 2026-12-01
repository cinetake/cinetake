//! Persistence must replace only the requested project, never a neighboring file.

use std::path::Path;

use ct_model::Project;

#[path = "project_save/fixture.rs"]
mod fixture;
use fixture::{OwnedDirectory, entries};

#[path = "project_save/concurrent.rs"]
mod concurrent;

fn project(width: u32) -> Project {
    let mut project = Project::default();
    project.settings.canvas = [width, 720];
    project
}

#[test]
fn saving_preserves_an_existing_tmp_save_neighbor() {
    let directory = OwnedDirectory::new();
    let destination = directory.path().join("edit.ctproj");
    let neighbor = directory.path().join("edit.tmp-save");
    std::fs::write(&neighbor, b"unrelated neighbor bytes").unwrap();
    let project = project(1280);

    project.save(&destination).unwrap();

    assert_eq!(Project::load(&destination).unwrap(), project);
    assert!(
        neighbor.is_file(),
        "saving removed an unrelated neighboring file"
    );
    assert_eq!(
        std::fs::read(&neighbor).unwrap(),
        b"unrelated neighbor bytes"
    );
    assert_eq!(entries(directory.path()), ["edit.ctproj", "edit.tmp-save"]);
}

#[test]
fn saving_replaces_an_existing_project_with_the_complete_new_document() {
    let directory = OwnedDirectory::new();
    let destination = directory.path().join("edit.ctproj");
    let old = project(1280);
    old.save(&destination).unwrap();
    assert_eq!(Project::load(&destination).unwrap(), old);
    let replacement = project(1920);

    replacement.save(&destination).unwrap();

    assert_eq!(Project::load(&destination).unwrap(), replacement);
    assert_eq!(
        std::fs::read_to_string(&destination).unwrap(),
        replacement.to_json(Some(directory.path())).unwrap()
    );
    assert_eq!(entries(directory.path()), ["edit.ctproj"]);
}

#[test]
fn failed_publication_removes_only_its_owned_temporary_file() {
    let directory = OwnedDirectory::new();
    let destination = directory.path().join("blocked.ctproj");
    std::fs::create_dir(&destination).unwrap();
    std::fs::write(destination.join("keep.txt"), b"existing directory content").unwrap();

    assert!(project(1280).save(&destination).is_err());

    assert_eq!(
        std::fs::read(destination.join("keep.txt")).unwrap(),
        b"existing directory content"
    );
    assert_eq!(entries(directory.path()), ["blocked.ctproj"]);
    assert_eq!(entries(&destination), ["keep.txt"]);
}

#[test]
fn failed_publication_preserves_an_existing_tmp_save_neighbor() {
    let directory = OwnedDirectory::new();
    let destination = directory.path().join("blocked.ctproj");
    let neighbor = directory.path().join("blocked.tmp-save");
    std::fs::create_dir(&destination).unwrap();
    std::fs::write(&neighbor, b"unrelated neighbor bytes").unwrap();

    assert!(project(1280).save(&destination).is_err());

    assert!(destination.is_dir());
    assert_eq!(
        std::fs::read(&neighbor).unwrap(),
        b"unrelated neighbor bytes"
    );
    assert_eq!(
        entries(directory.path()),
        ["blocked.ctproj", "blocked.tmp-save"]
    );
    assert!(entries(&destination).is_empty());
}

#[test]
fn relative_basename_save_works_without_changing_the_parent_working_directory() {
    const CHILD_DIRECTORY: &str = "CT_MODEL_PROJECT_SAVE_CHILD_DIRECTORY";
    if let Some(directory) = std::env::var_os(CHILD_DIRECTORY) {
        assert_eq!(
            std::env::current_dir().unwrap().canonicalize().unwrap(),
            Path::new(&directory)
        );
        let project = project(1280);
        project.save(Path::new("relative.ctproj")).unwrap();
        assert_eq!(
            Project::load(Path::new("relative.ctproj")).unwrap(),
            project
        );
        assert_eq!(entries(Path::new(".")), ["relative.ctproj"]);
        return;
    }

    let directory = OwnedDirectory::new();
    let original_cwd = std::env::current_dir().unwrap();
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "relative_basename_save_works_without_changing_the_parent_working_directory",
            "--nocapture",
        ])
        .current_dir(directory.path())
        .env(CHILD_DIRECTORY, directory.path())
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "isolated basename save failed: {}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(std::env::current_dir().unwrap(), original_cwd);
    assert_eq!(
        Project::load(&directory.path().join("relative.ctproj")).unwrap(),
        project(1280)
    );
    assert_eq!(entries(directory.path()), ["relative.ctproj"]);
}
#[test]
fn project_settings_with_zero_dimensions_or_clocks_cannot_replace_or_reopen_a_save() {
    let owned = tempfile::tempdir().unwrap();
    let path = owned.path().join("edit.ctproj");
    let valid = Project::default();
    valid.save(&path).unwrap();
    let original = std::fs::read(&path).unwrap();
    for field in 0..5 {
        let mut candidate = valid.clone();
        match field {
            0 => candidate.settings.canvas[0] = 0,
            1 => candidate.settings.canvas[1] = 0,
            2 => candidate.settings.frame_rate.num = 0,
            3 => candidate.settings.frame_rate.den = 0,
            _ => candidate.settings.sample_rate = 0,
        }
        assert!(candidate.save(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), original);
        let raw = serde_json::to_string(&candidate).unwrap();
        assert!(Project::from_json(&raw, None).is_err());
    }
    let rate = ct_model::FrameRate::new(u32::MAX, u32::MAX);
    assert_eq!(rate.nominal_fps(), 1);
}
