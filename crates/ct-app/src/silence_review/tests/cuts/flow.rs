use super::*;

#[test]
fn exact_and_adjusted_real_source_cut_make_one_step_and_cannot_apply_twice() {
    let fixture = fixture::Fixture::new();
    for inward in [false, true] {
        let (ctx, mut app) = setup(&fixture);
        let original = app.root_project().clone();
        let before = history(&app);
        ready(&mut app, &ctx);
        select(&mut app, 0);
        assert_eq!(current_cut(&app).unwrap(), ms(5_000)..ms(5_200));
        if inward {
            choose_inward(&mut app);
        }
        assert_eq!(
            history(&app),
            before,
            "review and adjustment are runtime-only"
        );
        assert_eq!(commands::Command::Apply.stable_id(), "silence.apply");
        assert!(commands::Command::Apply.enabled(&app));
        let cut = current_cut(&app).unwrap();
        if inward {
            crate::palette_commands::Command::SilenceReview(commands::Command::Apply)
                .execute(&mut app, &ctx);
        } else {
            apply(&mut app);
        }
        let clips = &app.project().timeline.tracks[0].clips;
        let spans: Vec<_> = clips
            .iter()
            .map(|c| (c.start, c.duration, c.source_in))
            .collect();
        let expected = if inward {
            vec![(ms(5_000), ms(50), ms(500)), (ms(5_050), ms(850), ms(800))]
        } else {
            vec![(ms(5_000), ms(800), ms(900))]
        };
        assert_eq!(spans, expected, "trimmed 2x source is mapped exactly once");
        for now_ms in [5_025, 5_075, 5_500, 5_750] {
            let now = ms(now_ms);
            if let Some(clip) = clips
                .iter()
                .find(|clip| clip.start <= now && now < clip.end())
            {
                let original_time = if now < cut.start {
                    now
                } else {
                    now + (cut.end - cut.start)
                };
                assert_eq!(
                    clip.source_time(now),
                    ms(500) + (original_time - ms(5_000)) * 2
                );
            }
        }
        assert_eq!(app.state.timeline.range, None);
        assert_eq!(app.state.playhead, cut.start);
        assert!(app.preview.is_none());
        assert!(!app.player.is_playing());
        assert!(app.silence_review.ranges().is_empty());
        assert!(current_cut(&app).is_err());
        assert!(!commands::Command::Apply.enabled(&app));
        let edited = app.root_project().clone();
        let after = history(&app);
        // Even an already queued direct command cannot reuse the prior coordinates.
        app.state.timeline.range = Some((cut.start, cut.end));
        apply(&mut app);
        assert_eq!(history(&app), after);
        assert_eq!(app.state.timeline.range, Some((cut.start, cut.end)));
        assert_one_undo(&mut app, &ctx, &original, &edited);
    }
}

#[test]
fn unmodified_query_keeps_exact_ticks_and_outward_or_ambiguous_manual_range_is_refused() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app) = setup(&fixture);
    ready(&mut app, &ctx);
    let exact = ms(5_050) + Time::from_ticks(1)..ms(5_150) - Time::from_ticks(1);
    app.state.timeline.range = Some((exact.start, exact.end));
    let before = history(&app);
    for _ in 0..3 {
        assert_eq!(current_cut(&app).unwrap(), exact);
        assert_eq!(app.state.timeline.range, Some((exact.start, exact.end)));
    }
    assert_eq!(history(&app), before);
    for range in [
        ms(4_999)..ms(5_100),
        ms(5_100)..ms(5_201),
        ms(5_100)..ms(5_100),
        ms(5_150)..ms(5_050),
        ms(5_200)..ms(5_800),
    ] {
        app.state.timeline.range = Some((range.start, range.end));
        assert!(current_cut(&app).is_err(), "accepted {range:?}");
        assert_rejected_preserves_review(&mut app, &ctx);
    }
    app.state.timeline.range = Some((exact.start, exact.end));
    app.silence_review.ranges.push(ms(5_040)..ms(5_160));
    assert!(
        current_cut(&app).is_err(),
        "two containing candidates are ambiguous"
    );
    assert_rejected_preserves_review(&mut app, &ctx);
}
