use super::*;

#[test]
fn selection_away_and_back_cannot_revive_draft_even_without_a_paint() {
    let (_, mut app, id) = setup();
    let other = app.project().timeline.captions.cues[1].id;
    assert!(open(&mut app, id));
    assert!(set_edge(&mut app, Edge::Entry, ms(500)));
    let before = history(&app);
    super::super::super::select(&mut app, Some(other));
    super::super::super::select(&mut app, Some(id));
    assert!(!apply(&mut app));
    assert_eq!(history(&app), before);
    assert!(app.state.caption_fade.is_none());
}

#[test]
fn new_document_same_ids_and_group_navigation_roundtrip_reject_old_drafts() {
    let (_, mut app, id) = setup();
    assert!(open(&mut app, id));
    let same_project = app.root_project().clone();
    app.doc = Document::new(same_project, None);
    let before = history(&app);
    assert!(!apply(&mut app));
    assert_eq!(history(&app), before);
    let group = grouped(&mut app, false);
    assert!(open(&mut app, id));
    assert!(app.doc.editor.focus(vec![]));
    assert!(app.doc.editor.focus(vec![group]));
    let before = history(&app);
    assert!(!apply(&mut app));
    assert_eq!(history(&app), before);
}

#[test]
fn accepted_text_style_bounds_curve_and_history_changes_invalidate_without_overwrite() {
    for variant in 0..5 {
        let (_, mut app, id) = setup();
        assert!(open(&mut app, id));
        assert!(set_edge(&mut app, Edge::Entry, ms(500)));
        app.edit("Intervening edit", |project| {
            let caption = project.timeline.captions.cue_mut(id).unwrap();
            match variant {
                0 => caption.text.push('!'),
                1 => caption.style.text.italic = true,
                2 => caption.end += Time(1),
                3 => caption.fade.as_mut().unwrap().shift(Time(1)),
                _ => caption.text.push('!'),
            }
            Ok(())
        })
        .unwrap();
        if variant == 4 {
            assert!(app.doc.editor.undo());
            assert_eq!(cue(&app, id).text, "Keep exact text");
        }
        let before = history(&app);
        assert!(!apply(&mut app), "variant {variant}");
        assert_eq!(history(&app), before);
        assert!(app.state.caption_fade.is_none());
    }
}

#[test]
fn nested_apply_is_one_root_step_and_inherited_lock_refuses_open() {
    let (_, mut app, id) = setup();
    let group = grouped(&mut app, false);
    let before = app.root_project().clone();
    assert!(open(&mut app, id));
    assert!(set_edge(&mut app, Edge::Exit, ms(600)));
    assert!(apply(&mut app));
    let after = app.root_project().clone();
    assert_eq!(after.timeline.captions, before.timeline.captions);
    let prior = before.timeline.clip(group).unwrap();
    let current = after.timeline.clip(group).unwrap();
    assert_eq!(
        (
            current.start,
            current.duration,
            current.speed,
            current.source_in
        ),
        (prior.start, prior.duration, prior.speed, prior.source_in)
    );
    assert_eq!(
        cue(&app, id).fade.as_ref().unwrap().opacity_at(ms(1_700)),
        0.5
    );
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before);
    assert!(!app.doc.editor.can_undo());
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &after);
    let (_, mut locked, id) = setup();
    grouped(&mut locked, true);
    let before = history(&locked);
    assert!(!open(&mut locked, id));
    assert!(!apply(&mut locked));
    assert_eq!(history(&locked), before);
}

#[test]
fn prior_typing_finishes_before_open_and_new_typing_invalidates_before_finish() {
    let (_, mut app, id) = setup();
    let original = app.root_project().clone();
    app.edit_project_live("Earlier typing", |project| {
        project
            .timeline
            .captions
            .cue_mut(id)
            .unwrap()
            .text
            .push('!');
        Ok(())
    });
    assert!(!app.doc.editor.can_undo());
    assert!(open(&mut app, id));
    assert_eq!(app.doc.editor.undo_label(), Some("Earlier typing"));
    let typed = app.root_project().clone();
    assert!(set_edge(&mut app, Edge::Entry, ms(500)));
    assert!(apply(&mut app));
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &typed);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert!(!app.doc.editor.can_undo());

    assert!(open(&mut app, id));
    app.edit_project_live("Later typing", |project| {
        project
            .timeline
            .captions
            .cue_mut(id)
            .unwrap()
            .text
            .push('?');
        Ok(())
    });
    let before = history(&app);
    assert!(!apply(&mut app));
    assert_eq!(
        history(&app),
        before,
        "stale Apply must not commit a later gesture"
    );
    assert!(!app.doc.editor.can_undo());
    app.finish_live_edit();
    assert_eq!(app.doc.editor.undo_label(), Some("Later typing"));
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &original);
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn invalid_or_disabled_cue_refuses_without_a_model_edit() {
    for (start, end, enabled) in [
        (Time::ZERO, Time::ZERO, true),
        (Time(i64::MIN), Time(i64::MAX), true),
        (ms(1_000), ms(3_000), false),
    ] {
        let (_, mut app, id) = setup();
        let mut project = app.root_project().clone();
        let caption = project.timeline.captions.cue_mut(id).unwrap();
        caption.start = start;
        caption.end = end;
        if !enabled {
            caption.fade = None;
        }
        app.doc = Document::new(project, None);
        let before = history(&app);
        assert!(!open(&mut app, id));
        assert_eq!(history(&app), before);
    }
}
