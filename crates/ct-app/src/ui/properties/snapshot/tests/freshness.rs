use super::{fixture::*, *};

#[test]
fn repeated_snapshot_reuses_arc_but_live_mutation_preserves_old_reader() {
    let (_, mut app, id, _) = fixture();
    let initial_project = app.root_project().clone();
    let old = get(&mut app, id).unwrap();
    let again = get(&mut app, id).unwrap();
    assert!(Arc::ptr_eq(&old, &again));
    drop(again);
    let initial_revision = app.doc.editor.revision();
    app.edit_clip_live("Live snapshot mutation", id, |clip| {
        clip.name = Some("Live intermediate value".into());
    });
    assert!(app.doc.editor.revision() > initial_revision);
    assert_eq!(
        app.properties_snapshot.selected.as_ref().unwrap().revision,
        initial_revision,
        "an existing snapshot keeps its pre-widget generation"
    );
    assert_eq!(old.name.as_deref(), Some("Actual selected color"));
    let changed = get(&mut app, id).unwrap();
    assert!(!Arc::ptr_eq(&old, &changed));
    assert_eq!(changed.name.as_deref(), Some("Live intermediate value"));
    let changed_project = app.root_project().clone();
    app.finish_live_edit();
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &initial_project);
    let undone = get(&mut app, id).unwrap();
    assert_eq!(undone.as_ref(), old.as_ref());
    assert!(!Arc::ptr_eq(&undone, &old));
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &changed_project);
    let redone = get(&mut app, id).unwrap();
    assert_eq!(redone.as_ref(), changed.as_ref());
    assert!(!Arc::ptr_eq(&redone, &changed));
    assert_eq!(old.name.as_deref(), Some("Actual selected color"));
}

#[test]
fn equal_numbered_public_editor_replacement_checks_actual_hidden_payload() {
    let (_, mut app, id, _) = fixture();
    let old = get(&mut app, id).unwrap();
    let before = stamp(&app);
    let mut replacement = app.root_project().clone();
    let at = replacement.timeline.find(id).unwrap();
    replacement.timeline.tracks[at.track].clips[at.index].markers[0].label =
        "Different hidden marker in replacement editor".into();
    replacement.timeline.validate().unwrap();
    app.doc.editor = ScopedEditor::new(replacement);
    assert_eq!(
        stamp(&app),
        before,
        "all numeric owner fields deliberately repeat"
    );
    let fresh = get(&mut app, id).unwrap();
    assert!(
        !Arc::ptr_eq(&old, &fresh),
        "equal owner numbers cannot authorize stale content"
    );
    assert_eq!(
        fresh.markers[0].label,
        "Different hidden marker in replacement editor"
    );
    assert_eq!(old.markers[0].label, "Stored marker payload");
    assert!(Arc::ptr_eq(&fresh, &get(&mut app, id).unwrap()));
}

#[test]
fn old_snapshot_drops_after_last_external_reader_without_retaining_history() {
    let (_, mut app, id, _) = fixture();
    let old = get(&mut app, id).unwrap();
    let weak = Arc::downgrade(&old);
    app.edit_clip_live("Replace retained payload", id, |clip| {
        clip.name = Some("Changed".into())
    });
    let new = get(&mut app, id).unwrap();
    assert!(!Arc::ptr_eq(&old, &new));
    assert!(
        weak.upgrade().is_some(),
        "the in-flight immutable reader remains valid"
    );
    drop(old);
    assert!(
        weak.upgrade().is_none(),
        "the cache retains only the new selected snapshot"
    );
    app.finish_live_edit();
    assert!(
        app.doc.editor.can_undo(),
        "normal model history is independent of Arc retention"
    );
}
