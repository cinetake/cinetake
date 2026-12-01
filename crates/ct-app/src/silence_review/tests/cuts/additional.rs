//! Additional cut boundaries and pre-existing typing gestures. Child of tests::cuts.
use super::*;
use ct_model::timeline::MIN_CLIP_DURATION;

#[test]
fn tail_minimum_zero_outside_and_one_tick_cut_have_distinct_eligibility() {
    let fixture = fixture::Fixture::new();
    for case in 0..4 {
        let (ctx, mut app) = setup(&fixture);
        let selected = app.state.selection[0];
        let mut project = app.root_project().clone();
        let start = ms(5_050);
        let end = if case == 3 {
            start + Time(1)
        } else {
            ms(5_150)
        };
        let (foreign_start, foreign_end) = match case {
            0 => (ms(5_000), end + MIN_CLIP_DURATION),
            1 => (ms(5_000), end + MIN_CLIP_DURATION - Time(1)),
            2 => (start, end),
            _ => (ms(5_000), ms(5_200)),
        };
        project
            .timeline
            .insert_clip(1, color(foreign_start, foreign_end - foreign_start))
            .unwrap();
        replace_project(&mut app, &ctx, project, selected);
        ready(&mut app, &ctx);
        select(&mut app, 0);
        assert!(adjust(&mut app, true, start));
        assert!(adjust(&mut app, false, end));
        if case == 1 {
            assert_eq!(
                current_cut(&app),
                Err(crate::silence_review::CutError::Fragment)
            );
            assert_rejected_preserves_review(&mut app, &ctx);
            continue;
        }
        assert_eq!(current_cut(&app).unwrap(), start..end, "case {case}");
        let original = app.root_project().clone();
        apply(&mut app);
        let clips = &app.project().timeline.tracks[1].clips;
        match case {
            0 => {
                assert_eq!(clips.len(), 2);
                assert_eq!((clips[0].start, clips[0].duration), (ms(5_000), ms(50)));
                assert_eq!(
                    (clips[1].start, clips[1].duration),
                    (start, MIN_CLIP_DURATION)
                );
            }
            2 => assert!(
                clips.is_empty(),
                "exactly removed clip has no outside fragment"
            ),
            _ => {
                assert_eq!(clips.len(), 2);
                assert_eq!((clips[0].start, clips[0].duration), (ms(5_000), ms(50)));
                assert_eq!(
                    (clips[1].start, clips[1].duration, clips[1].source_in),
                    (start, ms(150) - Time(1), ms(50) + Time(1))
                );
                let selected = &app.project().timeline.tracks[0].clips;
                assert_eq!(selected.len(), 2);
                assert_eq!(selected[1].source_in, ms(600) + Time(2));
                assert_eq!(selected[1].duration, ms(950) - Time(1));
            }
        }
        let edited = app.root_project().clone();
        assert_one_undo(&mut app, &ctx, &original, &edited);
    }
}

#[test]
fn analysis_during_open_typing_keeps_prior_typing_and_cut_as_separate_undo_steps() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app) = setup(&fixture);
    let original = app.root_project().clone();
    let selected = app.state.selection[0];
    app.edit_clip_live("Prior text gesture", selected, |clip| {
        clip.name = Some("Typed before analysis".into());
    });
    assert!(
        !app.is_dragging_edit(),
        "keyboard gesture has no held pointer"
    );
    assert!(!app.doc.editor.can_undo(), "typing is still uncommitted");
    let typed = app.root_project().clone();
    assert_ne!(typed, original);
    ready(&mut app, &ctx);
    choose_inward(&mut app);
    assert!(
        current_cut(&app).is_ok(),
        "analysis belongs to the typed revision"
    );
    apply(&mut app);
    let edited = app.root_project().clone();
    assert_ne!(edited, typed);
    app.execute(&ctx, Action::Undo);
    assert_eq!(
        app.root_project(),
        &typed,
        "first Undo removes only the cut"
    );
    assert!(app.doc.editor.can_undo());
    app.execute(&ctx, Action::Undo);
    assert_eq!(
        app.root_project(),
        &original,
        "second Undo removes prior typing"
    );
    assert!(!app.doc.editor.can_undo());
    app.execute(&ctx, Action::Redo);
    assert_eq!(app.root_project(), &typed);
    app.execute(&ctx, Action::Redo);
    assert_eq!(app.root_project(), &edited);
}

#[test]
fn failed_cut_can_finish_prior_typing_without_recording_a_cut_or_clearing_review() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app) = setup(&fixture);
    let selected = app.state.selection[0];
    let mut project = app.root_project().clone();
    let partner = project
        .timeline
        .insert_clip(1, color(ms(4_900), ms(1_300)))
        .unwrap();
    project.timeline.link_clips(&[selected, partner]).unwrap();
    project.timeline.tracks[1].locked = true;
    replace_project(&mut app, &ctx, project, selected);
    let original = app.root_project().clone();
    app.edit_clip_live("Prior text gesture", selected, |clip| {
        clip.name = Some("Typed before analysis".into());
    });
    assert!(!app.doc.editor.can_undo());
    let typed = app.root_project().clone();
    ready(&mut app, &ctx);
    choose_inward(&mut app);
    assert!(current_cut(&app).is_ok());
    let revision = app.doc.editor.revision();
    let dirty = app.doc.is_dirty();
    let range = app.state.timeline.range;
    let at = app.state.playhead;
    let candidates = app.silence_review.ranges().to_vec();
    apply(&mut app);
    assert_eq!(app.root_project(), &typed);
    assert_eq!(app.doc.editor.revision(), revision);
    assert_eq!(app.doc.is_dirty(), dirty);
    assert_eq!(app.state.timeline.range, range);
    assert_eq!(app.state.playhead, at);
    assert_eq!(app.silence_review.phase(), Phase::Ready);
    assert_eq!(app.silence_review.ranges(), candidates);
    assert_eq!(app.doc.editor.undo_label(), Some("Prior text gesture"));
    let finished = history(&app);
    commands::Command::Apply.execute(&mut app, &ctx);
    assert_eq!(
        history(&app),
        finished,
        "retry must not create another undo step"
    );
    app.execute(&ctx, Action::Undo);
    assert_eq!(
        app.root_project(),
        &original,
        "only the prior typing was committed"
    );
    assert!(
        !app.doc.editor.can_undo(),
        "failed cut created no history step"
    );
    app.execute(&ctx, Action::Redo);
    assert_eq!(app.root_project(), &typed);
}
