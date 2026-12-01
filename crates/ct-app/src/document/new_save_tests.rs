use super::*;

#[test]
fn new_save_is_no_clobber_and_changes_saved_state_only_after_publication() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("new.ctproj");
    let mut doc = Document::new(Project::default(), None);
    doc.editor
        .apply("marker", |p| {
            p.timeline.add_marker(ct_model::Time::ZERO, "keep");
            Ok::<_, ()>(())
        })
        .unwrap();
    let owner = doc.editor.owner();
    let before = doc.root_project().clone();
    std::fs::write(&path, b"foreign bytes").unwrap();
    assert!(doc.save_as_new_in(&path, &[]).is_err());
    assert!(doc.is_dirty());
    assert!(doc.path.is_none());
    assert_eq!(std::fs::read(&path).unwrap(), b"foreign bytes");
    let fresh = dir.path().join("fresh.ctproj");
    doc.save_as_new_in(&fresh, &[]).unwrap();
    assert_eq!(doc.path.as_deref(), Some(fresh.as_path()));
    assert!(!doc.is_dirty());
    assert_eq!(doc.editor.owner(), owner);
    assert_eq!(doc.root_project(), &before);
    assert_eq!(Project::load(&fresh).unwrap(), before);
    assert!(doc.editor.can_undo());
    doc.editor.undo();
    assert!(doc.is_dirty());
    doc.editor.redo();
    assert!(!doc.is_dirty());
}

#[test]
fn relative_save_destinations_keep_sibling_resources_portable() {
    let cwd = std::env::current_dir().unwrap();
    let dir = tempfile::tempdir_in(&cwd).unwrap();
    for managed in [false, true] {
        let folder = dir.path().join(if managed { "promoted" } else { "new" });
        std::fs::create_dir(&folder).unwrap();
        let logo = folder.join("logo.png");
        std::fs::write(&logo, b"portable resource").unwrap();
        let mut project = Project::default();
        project.settings.watermark = Some(ct_model::project::Watermark {
            path: logo,
            ..Default::default()
        });
        let mut doc = Document::new(project, None);
        let relative = folder.strip_prefix(&cwd).unwrap().join("movie.ctproj");
        if managed {
            doc.save_as_in_recovery_directories(&relative, std::slice::from_ref(&folder))
                .unwrap();
        } else {
            doc.save_as_new_in(&relative, &[]).unwrap();
        }
        let moved = folder.with_extension("moved");
        std::fs::rename(folder, &moved).unwrap();
        let reopened = Document::open(&moved.join("movie.ctproj")).unwrap();
        let moved_logo = &reopened.project().settings.watermark.as_ref().unwrap().path;
        assert_eq!(moved_logo, &moved.join("logo.png"));
        assert_eq!(std::fs::read(moved_logo).unwrap(), b"portable resource");
    }
}

#[test]
fn new_save_refuses_rootless_and_managed_recovery_parents_without_writes() {
    let dir = tempfile::tempdir().unwrap();
    let mut doc = Document::new(Project::default(), None);
    let path = dir.path().join("new.ctproj");
    assert!(doc.save_as_new_in(&path, &[dir.path().to_owned()]).is_err());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    std::fs::create_dir(dir.path().join(".ct-autosave-owners")).unwrap();
    assert!(doc.save_as_new_in(&path, &[]).is_err());
    assert!(!path.exists());
    assert!(doc.path.is_none());
    assert!(!doc.editor.can_undo());
}
