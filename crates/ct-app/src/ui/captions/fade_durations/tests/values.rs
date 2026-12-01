use super::*;

#[test]
fn asymmetric_apply_changes_only_fade_and_is_one_root_undo_step() {
    let (_, mut app, id) = setup();
    let before = history(&app);
    assert!(open(&mut app, id));
    assert!(set_edge(&mut app, Edge::Entry, ms(500)));
    assert!(set_edge(&mut app, Edge::Exit, ms(100)));
    assert_eq!(history(&app), before, "drafts cannot alter the project");
    assert!(apply(&mut app));
    let mut expected = before.0.clone();
    expected.timeline.captions.cue_mut(id).unwrap().fade =
        Some(CaptionFade::with_durations(ms(2_000), ms(500), ms(100)).unwrap());
    assert_eq!(app.root_project(), &expected);
    let fade = cue(&app, id).fade.as_ref().unwrap();
    assert_eq!(fade.opacity_at(ms(250)), 0.5);
    assert_eq!(fade.opacity_at(ms(1_950)), 0.5);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before.0);
    assert!(!app.doc.editor.can_undo(), "one Apply must create one step");
    assert!(app.doc.editor.redo());
    assert_eq!(app.root_project(), &expected);
}

#[test]
fn unchanged_apply_cancel_and_paint_preserve_history_and_exact_untouched_ticks() {
    let (ctx, mut app, id) = setup();
    let entry = ms(123) + Time(7);
    let exit = ms(456) + Time(11);
    let mut project = app.root_project().clone();
    project.timeline.captions.cue_mut(id).unwrap().fade =
        Some(CaptionFade::with_durations(ms(2_000), entry, exit).unwrap());
    app.doc = Document::new(project, None);
    let before = history(&app);
    assert!(open(&mut app, id));
    for _ in 0..3 {
        paint(&ctx, &mut app, id);
    }
    assert_eq!(values(&app), Some((entry, exit)));
    assert!(apply(&mut app));
    assert_eq!(history(&app), before);
    assert!(open(&mut app, id));
    assert!(set_edge(&mut app, Edge::Entry, ms(700)));
    assert_eq!(values(&app), Some((ms(700), exit)));
    cancel(&mut app);
    assert_eq!(history(&app), before);
    assert!(values(&app).is_none());
    assert!(open(&mut app, id));
    assert!(set_edge(&mut app, Edge::Exit, Time(i64::MAX)));
    assert_eq!(values(&app), Some((entry, ms(2_000) - entry)));
    assert!(set_edge(&mut app, Edge::Exit, Time(-1)));
    assert_eq!(values(&app), Some((entry, Time::ZERO)));
    assert!(apply(&mut app));
    assert_eq!(
        cue(&app, id).fade.as_ref().unwrap().durations(ms(2_000)),
        Some((entry, Time::ZERO))
    );
}

#[test]
fn phase_preserved_custom_curve_is_not_canonicalized_by_open_paint_or_cancel() {
    let (ctx, mut app, id) = setup();
    let mut project = app.root_project().clone();
    project
        .timeline
        .captions
        .cue_mut(id)
        .unwrap()
        .fade
        .as_mut()
        .unwrap()
        .shift(Time(-1));
    app.doc = Document::new(project, None);
    let before = history(&app);
    assert!(open(&mut app, id));
    assert!(app.state.caption_fade.as_ref().unwrap().custom);
    assert_eq!(values(&app), Some((ms(200), ms(200))));
    paint(&ctx, &mut app, id);
    assert_eq!(history(&app), before);
    cancel(&mut app);
    assert_eq!(history(&app), before);
    assert!(open(&mut app, id));
    assert!(set_edge(&mut app, Edge::Entry, ms(500)));
    assert!(apply(&mut app));
    assert_eq!(
        cue(&app, id).fade.as_ref().unwrap().opacity_at(ms(250)),
        0.5
    );
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before.0);
    assert!(!app.doc.editor.can_undo());
}

#[test]
fn one_tick_cues_support_each_explicit_edge_without_changing_the_other() {
    for (entry, exit, first) in [(Time(1), Time::ZERO, 0.0), (Time::ZERO, Time(1), 1.0)] {
        let (_, mut app, id) = setup();
        let mut project = app.root_project().clone();
        let caption = project.timeline.captions.cue_mut(id).unwrap();
        caption.end = caption.start + Time(1);
        caption.fade = Some(CaptionFade::preset(Time(1)));
        app.doc = Document::new(project, None);
        assert!(open(&mut app, id));
        assert_eq!(values(&app), Some((Time::ZERO, Time::ZERO)));
        assert!(set_edge(&mut app, Edge::Entry, entry));
        assert!(set_edge(&mut app, Edge::Exit, exit));
        assert!(apply(&mut app));
        let fade = cue(&app, id).fade.as_ref().unwrap();
        assert_eq!(fade.durations(Time(1)), Some((entry, exit)));
        assert_eq!(fade.opacity_at(Time::ZERO), first);
    }
}
