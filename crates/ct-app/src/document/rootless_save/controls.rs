use super::*;

#[test]
fn missing_and_nondirectory_catalog_entries_do_not_obstruct_ordinary_saves() {
    let temporary = tempfile::tempdir().unwrap();
    let missing = temporary.path().join("missing");
    let file = temporary.path().join("not-a-directory");
    fs::write(&file, b"keep").unwrap();
    let directories = vec![missing, file.clone(), file.join("child")];
    let path = temporary.path().join("ordinary.ctproj");
    let mut doc = Document::new(Project::default(), None);
    edit(&mut doc, 39);
    doc.save_as_in_recovery_directories(&path, &directories)
        .unwrap();
    assert_eq!(fs::read(&path).unwrap(), saved_bytes(&doc, &path));
    assert_eq!(fs::read(&file).unwrap(), b"keep");
    rootless(temporary.path());
    assert_eq!(fs::read_dir(temporary.path()).unwrap().count(), 2);
}

#[test]
fn outside_hardlink_and_child_directory_do_not_inherit_recovery_classification() {
    let temporary = tempfile::tempdir().unwrap();
    let directories = catalog(temporary.path());
    let source = directories[1].join("orphan.ctproj");
    Project::default().save(&source).unwrap();
    let original = fs::read(&source).unwrap();
    let child = directories[1].join("ordinary-child");
    fs::create_dir(&child).unwrap();
    for path in [
        temporary.path().join("hardlink.ctproj"),
        child.join("nested.ctproj"),
    ] {
        fs::hard_link(&source, &path).unwrap();
        assert!(same_file::is_same_file(&source, &path).unwrap());
        let mut doc = Document::open(&path).unwrap();
        edit(&mut doc, 43);
        doc.save_as_in_recovery_directories(&path, &directories)
            .unwrap();
        assert_eq!(fs::read(&path).unwrap(), saved_bytes(&doc, &path));
        assert_eq!(fs::read(&source).unwrap(), original);
        assert!(!same_file::is_same_file(&source, &path).unwrap());
        rootless(path.parent().unwrap());
    }
    assert_eq!(autosave_files_in(&directories), vec![source]);
    rootless(&directories[1]);
}

#[test]
fn rootless_publication_failure_retains_own_checkpoint_and_can_retry() {
    let temporary = tempfile::tempdir().unwrap();
    let directories = catalog(temporary.path());
    let own = temporary.path().join("owned");
    let path = directories[1].join("blocked.ctproj");
    fs::create_dir(&path).unwrap();
    let protected = path.join("unrelated");
    fs::write(&protected, b"keep").unwrap();
    let mut doc = Document::new(Project::default(), None);
    edit(&mut doc, 44);
    doc.checkpoint_recovery_in(&own).unwrap();
    let checkpoint = doc.autosave_file.clone();
    let bytes = fs::read(&checkpoint).unwrap();
    let undo = doc.editor.undo_id();
    rootless(&directories[1]);
    assert!(
        doc.save_as_in_recovery_directories(&path, &directories)
            .is_err()
    );
    assert_eq!(fs::read(&protected).unwrap(), b"keep");
    assert_eq!(fs::read(&checkpoint).unwrap(), bytes);
    assert!(doc.is_dirty() && doc.has_autosave);
    assert_eq!(doc.path, None);
    assert_eq!(doc.editor.undo_id(), undo);
    fs::remove_file(protected).unwrap();
    fs::remove_dir(&path).unwrap();
    doc.save_as_in_recovery_directories(&path, &directories)
        .unwrap();
    assert_eq!(fs::read(&path).unwrap(), saved_bytes(&doc, &path));
    assert!(!checkpoint.exists() && !doc.is_dirty());
    assert!(Document::from_recovery(&path).is_err());
}

#[cfg(any(windows, unix))]
#[test]
fn actual_directory_alias_retains_rootless_saved_authority() {
    let temporary = tempfile::tempdir().unwrap();
    let directories = catalog(temporary.path());
    let alias = temporary.path().join("alias");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&directories[1], &alias).unwrap();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let script = temporary.path().join("junction.ps1");
        fs::write(&script, b"param([string]$Link,[string]$Target)\n$ErrorActionPreference='Stop'\nNew-Item -ItemType Junction -Path $Link -Value $Target | Out-Null\n").unwrap();
        let result = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(script)
            .arg(&alias)
            .arg(&directories[1])
            .creation_flags(0x08000000)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "junction fixture: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    assert!(same_file::is_same_file(&alias, &directories[1]).unwrap());
    let path = alias.join("aliased.ctproj");
    let mut doc = Document::new(Project::default(), None);
    edit(&mut doc, 51);
    rootless(&directories[1]);
    doc.save_as_in_recovery_directories(&path, &directories)
        .unwrap();
    assert_eq!(fs::read(&path).unwrap(), saved_bytes(&doc, &path));
    assert!(!doc.is_dirty());
    assert!(autosave_files_in(&directories).is_empty());
    assert!(Document::from_recovery(&directories[1].join("aliased.ctproj")).is_err());
    // Remove only the generated alias, never its target recursively.
    #[cfg(windows)]
    fs::remove_dir(&alias).unwrap();
    #[cfg(unix)]
    fs::remove_file(&alias).unwrap();
}

#[test]
fn indeterminate_catalog_identity_refuses_unmatched_save_but_later_match_wins() {
    let temporary = tempfile::tempdir().unwrap();
    let mut directories = catalog(temporary.path());
    // An actual invalid native path gives a deterministic identity error without
    // changing permissions or assuming that a directory handle denies metadata.
    directories.insert(0, PathBuf::from("invalid\0catalog"));
    let error = same_file::Handle::from_path(&directories[0]).unwrap_err();
    assert!(!matches!(
        error.kind(),
        std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
    ));
    let mut doc = Document::new(Project::default(), None);
    edit(&mut doc, 55);
    let path = temporary.path().join("ordinary.ctproj");
    let undo = doc.editor.undo_id();
    assert!(
        doc.save_as_in_recovery_directories(&path, &directories)
            .is_err(),
        "unknown catalog identity must not silently become a nonmatch"
    );
    assert!(!path.exists() && doc.is_dirty());
    assert_eq!(doc.path, None);
    assert_eq!(doc.editor.undo_id(), undo);
    rootless(temporary.path());
    let matched = directories[1].join("matched.ctproj");
    doc.save_as_in_recovery_directories(&matched, &directories)
        .unwrap();
    assert_eq!(fs::read(&matched).unwrap(), saved_bytes(&doc, &matched));
    assert!(Document::from_recovery(&matched).is_err());
    directories.remove(0);
    doc.save_as_in_recovery_directories(&path, &directories)
        .unwrap();
    assert_eq!(fs::read(&path).unwrap(), saved_bytes(&doc, &path));
    rootless(temporary.path());
}
