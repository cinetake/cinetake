use super::*;
use ct_model::timeline::MIN_CLIP_DURATION;

#[test]
fn locked_linked_partner_preserves_completed_review_range_and_history() {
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
    ready(&mut app, &ctx);
    choose_inward(&mut app);
    assert!(
        current_cut(&app).is_ok(),
        "the range preflight does not duplicate edit-link transactions"
    );
    assert_rejected_preserves_review(&mut app, &ctx);
    assert!(
        app.state
            .notice
            .as_ref()
            .is_some_and(|notice| notice.is_error)
    );
}

#[test]
fn locked_source_is_rejected_even_though_another_track_could_be_cut() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app) = setup(&fixture);
    let selected = app.state.selection[0];
    let mut project = app.root_project().clone();
    project
        .timeline
        .insert_clip(1, color(ms(4_900), ms(1_300)))
        .unwrap();
    project.timeline.tracks[0].locked = true;
    replace_project(&mut app, &ctx, project, selected);
    ready(&mut app, &ctx);
    select(&mut app, 0);
    assert!(current_cut(&app).is_err());
    assert!(!commands::Command::Apply.enabled(&app));
    assert_rejected_preserves_review(&mut app, &ctx);
}

#[test]
fn outside_fragment_guard_checks_other_unlocked_tracks_at_exact_minimum() {
    let fixture = fixture::Fixture::new();
    for below in [false, true] {
        let (ctx, mut app) = setup(&fixture);
        let selected = app.state.selection[0];
        let mut project = app.root_project().clone();
        let head = MIN_CLIP_DURATION - Time::from_ticks(i64::from(below));
        let foreign_start = ms(5_050) - head;
        project
            .timeline
            .insert_clip(1, color(foreign_start, ms(1_000)))
            .unwrap();
        replace_project(&mut app, &ctx, project, selected);
        ready(&mut app, &ctx);
        select(&mut app, 0);
        // Adjustment remains available even when a fragment makes Apply unavailable.
        assert!(adjust(&mut app, true, ms(5_050)));
        assert!(adjust(&mut app, false, ms(5_150)));
        if below {
            assert!(current_cut(&app).is_err());
            assert!(!commands::Command::Apply.enabled(&app));
            assert_rejected_preserves_review(&mut app, &ctx);
        } else {
            assert_eq!(current_cut(&app).unwrap(), ms(5_050)..ms(5_150));
            apply(&mut app);
            let clips = &app.project().timeline.tracks[1].clips;
            assert_eq!(clips.len(), 2);
            assert_eq!(
                (clips[0].start, clips[0].duration),
                (foreign_start, MIN_CLIP_DURATION)
            );
            assert_eq!(clips[1].start, ms(5_050));
        }
    }
}

#[test]
fn subminimum_outside_fragment_on_locked_unlinked_track_is_ignored_and_preserved() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app) = setup(&fixture);
    let selected = app.state.selection[0];
    let mut project = app.root_project().clone();
    project
        .timeline
        .insert_clip(1, color(ms(5_050) - Time::from_ticks(1), ms(1_000)))
        .unwrap();
    project.timeline.tracks[1].locked = true;
    let locked = project.timeline.tracks[1].clone();
    replace_project(&mut app, &ctx, project, selected);
    ready(&mut app, &ctx);
    choose_inward(&mut app);
    apply(&mut app);
    assert_eq!(app.project().timeline.tracks[1], locked);
    assert_eq!(app.project().timeline.tracks[0].clips.len(), 2);
}
