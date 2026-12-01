//! Preserve saved-in-place documents and avoid accumulating per-document metadata.
use super::*;

#[test]
fn saving_at_a_case_alias_of_a_released_unicode_checkpoint_respects_the_filesystem() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("MÄrchen.ctproj");
    let alias = dir.path().join("Märchen.ctproj");
    let mut doc = Document::new(Project::default(), None);
    doc.autosave_file = path.clone();
    doc.checkpoint_recovery_in(dir.path()).unwrap();
    let same_name = alias.exists() && same_file::is_same_file(&path, &alias).unwrap();
    doc.discard_autosave();
    doc.save_as(&alias).unwrap();
    assert_eq!(Project::load(&alias).unwrap(), *doc.root_project());
    assert_eq!(
        lease::Lease::available(&alias),
        !same_name,
        "promotion must follow the native name when this filesystem accepts the case alias"
    );
}

#[test]
fn saving_at_the_reserved_checkpoint_name_after_discard_preserves_it_as_a_project() {
    let dir = tempfile::tempdir().unwrap();
    let mut doc = Document::new(Project::default(), None);
    doc.checkpoint_recovery_in(dir.path()).unwrap();
    let path = doc.autosave_file.clone();
    doc.discard_autosave();
    assert!(!path.exists());
    doc.save_as(&path).unwrap();
    assert_eq!(Project::load(&path).unwrap(), *doc.root_project());
    drop(doc);
    assert!(
        !autosave_files_in(&[dir.path().to_owned()]).contains(&path),
        "a saved project at the now unowned checkpoint name must survive recovery"
    );
}

#[test]
fn fresh_discovery_and_direct_adoption_exclude_identical_promoted_saved_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let saved = dir.path().join("Reused autosave name.ctproj");
    let mut project = Project::default();
    project.settings.background[0] = 55;
    project.save(&saved).unwrap();
    let bytes = std::fs::read(&saved).unwrap();
    let mut owner = Document::from_recovery(&saved).unwrap();
    owner.save_as(&saved).unwrap();
    assert!(!owner.is_dirty());
    drop(owner);
    assert_eq!(
        std::fs::read(&saved).unwrap(),
        bytes,
        "deliberately identical saved payload"
    );
    assert!(
        !autosave_files_in(&[dir.path().to_owned()]).contains(&saved),
        "a newly discovered offer must exclude the promoted saved project"
    );
    assert!(
        Document::from_recovery(&saved).is_err(),
        "direct recovery must refuse the promoted saved project"
    );
    // File > Open still accepts an ordinary project at this name.
    let reopened = Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &project);
    assert!(!reopened.is_dirty());
    assert_eq!(std::fs::read(&saved).unwrap(), bytes);
    drop(reopened);
    dir.close().unwrap();
}

fn relative_entries(dir: &Path) -> Vec<PathBuf> {
    fn collect(directory: &Path, root: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(directory).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            out.push(path.strip_prefix(root).unwrap().to_owned());
            if entry.file_type().unwrap().is_dir() {
                collect(&path, root, out);
            }
        }
    }
    let mut out = Vec::new();
    collect(dir, dir, &mut out);
    out.sort();
    out
}

#[test]
fn discarded_independent_checkpoints_do_not_accumulate_per_document_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let unrelated = dir.path().join("keep-user-file");
    std::fs::write(&unrelated, b"preserve").unwrap();
    let mut warmed = None;
    for i in 0..16 {
        let mut owner = Document::new(Project::default(), None);
        owner
            .editor
            .apply("Generated dirty project", |p| {
                p.settings.background[0] = 50 + i;
                Ok::<_, ()>(())
            })
            .unwrap();
        owner.checkpoint_recovery_in(dir.path()).unwrap();
        assert!(owner.autosave_file.is_file());
        let path = owner.autosave_file.clone();
        owner.discard_autosave();
        drop(owner);
        assert!(!path.exists());
        let entries = relative_entries(dir.path());
        if let Some(initial) = warmed.as_ref() {
            assert_eq!(
                &entries, initial,
                "each retired checkpoint must clean up per-document metadata; a stable directory gate may remain"
            );
        } else {
            warmed = Some(entries);
        }
    }
    assert_eq!(std::fs::read(unrelated).unwrap(), b"preserve");
    dir.close().unwrap();
}
