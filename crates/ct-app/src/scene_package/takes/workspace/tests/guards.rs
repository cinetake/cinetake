use super::*;

#[test]
fn active_modal_recovery_offer_and_nested_focus_are_not_dismissed_for_workspace_switch() {
    let directory = tempfile::tempdir().unwrap();
    let mut app = app(directory.path());
    let workspace = create(&mut app, &directory.path().join("current.ctproj"));
    let next = directory.path().join("absent.ctproj");
    app.state.show_preferences = true;
    let before = unchanged(&app);
    assert!(matches!(
        Workspace::open(&mut app, &next),
        Err(WorkspaceError::Busy)
    ));
    assert!(app.state.show_preferences);
    assert_eq!(unchanged(&app), before);
    app.state.show_preferences = false;
    app.state
        .recovery
        .push(directory.path().join("offered.ctproj"));
    assert!(matches!(
        Workspace::create(&mut app, &next, [320, 180], FrameRate::FPS_30, 48_000),
        Err(WorkspaceError::Busy)
    ));
    assert_eq!(app.state.recovery.len(), 1);
    assert_eq!(unchanged(&app), before);
    app.state.recovery.clear();
    let group = app
        .doc
        .editor
        .apply_root_edit("Synthetic group", |project| {
            let clip = project.timeline.insert_clip(
                0,
                ct_model::Clip::new(
                    Time::ZERO,
                    Time::from_seconds(1.0),
                    ct_model::ClipSource::Color([20, 40, 60, 255]),
                    Time::ZERO,
                    None,
                ),
            )?;
            project.timeline.group_clips(&[clip])
        })
        .unwrap();
    app.doc.save_as(workspace.path()).unwrap();
    assert!(app.doc.editor.focus(vec![group]));
    assert!(!app.doc.is_dirty());
    let before = unchanged(&app);
    assert!(matches!(
        workspace.snapshot(&app),
        Err(WorkspaceError::NotRoot)
    ));
    assert!(matches!(
        Workspace::open(&mut app, workspace.path()),
        Err(WorkspaceError::NotRoot)
    ));
    assert_eq!(app.doc.editor.path(), [group]);
    assert_eq!(unchanged(&app), before);
    assert!(!next.exists());
}
