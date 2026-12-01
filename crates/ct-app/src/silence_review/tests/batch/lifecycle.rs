use super::*;

#[test]
fn stale_document_history_settings_selection_or_media_reject_without_erasing_marks() {
    let fixture = fixture::BatchFixture::new();
    for reason in 0..5 {
        let (ctx, mut app) = setup(&fixture);
        analyzed(&mut app, &ctx);
        two_marks(&mut app);
        let included = marks(&app);
        match reason {
            0 => app.doc = crate::document::Document::new(app.root_project().clone(), None),
            1 => {
                app.edit("Other edit", |p| {
                    p.timeline.tracks[0].name = Some("Changed".into());
                    Ok(())
                });
                assert!(app.doc.editor.undo());
            }
            2 => app.silence_review.settings.padding_ms = 101,
            3 => app.state.selection.clear(),
            _ => app.media.reload_path(app.doc.root_project(), &fixture.path),
        }
        assert_eq!(
            mark_current(&mut app),
            Err(BatchError::Cut(CutError::Stale))
        );
        rejected(&mut app, BatchError::Cut(CutError::Stale));
        assert_eq!(marks(&app), included);
        update(&mut app, &ctx);
        assert_eq!(marked_count(&app), 0);
        assert_eq!(app.silence_review.phase(), Phase::Stale);
        super::super::finish_assets(&mut app, &ctx);
    }
}

#[test]
fn cancel_retry_and_scope_roundtrip_never_inherit_included_indices() {
    let fixture = fixture::BatchFixture::new();
    let (ctx, mut app) = setup(&fixture);
    analyzed(&mut app, &ctx);
    two_marks(&mut app);
    cancel(&mut app);
    assert_eq!(marked_count(&app), 0);
    analyzed(&mut app, &ctx);
    assert_eq!(marked_count(&app), 0);
    two_marks(&mut app);
    start(&mut app, &ctx);
    assert_eq!(marked_count(&app), 0);
    super::super::ready(&mut app, &ctx);
    assert_eq!(marked_count(&app), 0);

    let child = app.state.selection[0];
    let mut project = app.root_project().clone();
    let inner = std::mem::take(&mut project.timeline);
    project.timeline.add_track(0);
    let group = project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                ms(30_000),
                ms(7_000),
                ClipSource::Group(Box::new(ct_model::Group::new(inner))),
                Time::ZERO,
                Some(ms(7_000)),
            ),
        )
        .unwrap();
    replace(&mut app, &ctx, project, group);
    crate::ui::groups::open(&mut app, group);
    app.state.selection = vec![child];
    analyzed(&mut app, &ctx);
    two_marks(&mut app);
    assert!(app.doc.editor.focus(vec![]));
    assert!(app.doc.editor.focus(vec![group]));
    rejected(&mut app, BatchError::Cut(CutError::Stale));
    clear_marked(&mut app);
    assert_eq!(marked_count(&app), 0);
}

#[test]
fn earlier_typing_is_a_separate_undo_but_batch_is_one_step() {
    let fixture = fixture::BatchFixture::new();
    let (ctx, mut app) = setup(&fixture);
    let selected = app.state.selection[0];
    let original = app.root_project().clone();
    app.edit_clip_live("Prior typing", selected, |clip| {
        clip.name = Some("Typed".into())
    });
    let typed = app.root_project().clone();
    assert!(!app.doc.editor.can_undo());
    analyzed(&mut app, &ctx);
    two_marks(&mut app);
    apply_marked(&mut app).unwrap();
    let edited = app.root_project().clone();
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &typed);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &typed);
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &edited);
}
