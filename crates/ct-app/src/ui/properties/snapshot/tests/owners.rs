use super::{fixture::*, *};

#[test]
fn new_document_with_identical_clip_retires_previous_owner() {
    let (_, mut app, id, _) = fixture();
    let old = get(&mut app, id).unwrap();
    let before = stamp(&app);
    let project = app.root_project().clone();
    app.doc = Document::new(project, None);
    let after = stamp(&app);
    assert_ne!(before.0, after.0);
    assert_eq!(
        (&before.1, &before.2, &before.3),
        (&after.1, &after.2, &after.3)
    );
    let fresh = get(&mut app, id).unwrap();
    assert_eq!(old.as_ref(), fresh.as_ref());
    assert!(
        !Arc::ptr_eq(&old, &fresh),
        "identical payload does not retain the old document owner"
    );
}

#[test]
fn equal_revision_and_local_clip_do_not_reuse_another_focused_path() {
    let (_, mut app, id, group) = fixture();
    let original = app.root_project().clone();
    // Change only a root timeline marker: selected Clip stays byte-for-byte equal.
    app.doc
        .editor
        .apply_untracked(|p| p.timeline.markers[0].label = "Root revision one".into());
    assert_eq!(app.doc.editor.revision(), 1);
    let old = get(&mut app, id).unwrap();
    let before = stamp(&app);
    app.doc.editor = ScopedEditor::new(original);
    assert!(app.doc.editor.focus(vec![group]));
    let after = stamp(&app);
    assert_eq!((before.0, before.1, before.2), (after.0, after.1, after.2));
    assert_ne!(before.3, after.3);
    assert_eq!(app.project().timeline.clip(id).unwrap(), old.as_ref());
    let fresh = get(&mut app, id).unwrap();
    assert!(
        !Arc::ptr_eq(&old, &fresh),
        "local ID equality does not cross focus ownership"
    );
}

#[test]
fn equal_revision_and_clip_do_not_reuse_another_history_epoch() {
    let (_, mut app, id, _) = fixture();
    let original = app.root_project().clone();
    app.edit("Undo owner", |p| {
        change_name(p, id, "Temporary tracked value");
        Ok(())
    })
    .unwrap();
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    let old = get(&mut app, id).unwrap();
    let before = stamp(&app);
    assert_eq!((before.1, before.2), (1, 2));
    let mut replacement = ScopedEditor::new(original);
    replacement.apply_untracked(|p| change_name(p, id, "Temporary untracked value"));
    replacement.apply_untracked(|p| change_name(p, id, "Actual selected color"));
    app.doc.editor = replacement;
    let after = stamp(&app);
    assert_eq!(
        (before.0, before.2, &before.3),
        (after.0, after.2, &after.3)
    );
    assert_ne!(before.1, after.1);
    assert_eq!(app.project().timeline.clip(id).unwrap(), old.as_ref());
    let fresh = get(&mut app, id).unwrap();
    assert!(
        !Arc::ptr_eq(&old, &fresh),
        "history ownership is not just revision and ClipId"
    );
}
