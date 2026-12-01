//! Navigation reuses actual mapped results without edits or new analysis.
use super::*;
use crate::silence_review::navigation as nav;
use commands::Command;

#[test]
fn navigation_selects_existing_speed_mapped_ranges_without_history_or_wrapping() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app) = setup(&fixture);
    ready(&mut app, &ctx);
    let before = history(&app);
    let ranges = app.silence_review.ranges().to_vec();
    assert_eq!(ranges.len(), 2);
    app.state.timeline.range = None;
    app.state.playhead = Time::from_seconds(200.0);
    assert!(!Command::Previous.enabled(&app));
    assert!(Command::Next.enabled(&app));
    Command::Previous.execute(&mut app, &ctx);
    assert_eq!(app.state.timeline.range, None);
    Command::Next.execute(&mut app, &ctx);
    assert_eq!(nav::selected_result(&app), Some(0));
    assert_eq!(
        app.state.timeline.range,
        Some((ranges[0].start, ranges[0].end))
    );
    assert_eq!(app.state.playhead, Time::from_millis(5_000));
    assert!(!Command::Previous.enabled(&app));
    assert_eq!(app.silence_review.reveal_result, Some(0));
    Command::Next.execute(&mut app, &ctx);
    assert_eq!(nav::selected_result(&app), Some(1));
    assert_eq!(
        app.state.timeline.range,
        Some((ranges[1].start, ranges[1].end))
    );
    assert_eq!(app.state.playhead, Time::from_millis(5_800));
    assert!(!Command::Next.enabled(&app));
    Command::Next.execute(&mut app, &ctx);
    assert_eq!(
        nav::selected_result(&app),
        Some(1),
        "no wrap at the last result"
    );
    Command::Previous.execute(&mut app, &ctx);
    assert_eq!(nav::selected_result(&app), Some(0));
    assert!(!app.player.is_playing());
    assert!(app.preview.is_none());
    assert_eq!(history(&app), before);
}

#[test]
fn manual_range_change_drops_result_position_and_restarts_next_at_first_result() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app) = setup(&fixture);
    ready(&mut app, &ctx);
    let before = history(&app);
    let range = app.silence_review.ranges()[1].clone();
    select(&mut app, 1);
    assert_eq!(nav::selected_result(&app), Some(1));
    app.state.timeline.range = Some((range.start, range.end + Time::from_ticks(1)));
    assert_eq!(
        nav::selected_result(&app),
        None,
        "same start is not the same selected range"
    );
    assert!(!Command::Previous.enabled(&app));
    assert!(Command::Next.enabled(&app));
    navigate(&mut app, Direction::Next);
    assert_eq!(nav::selected_result(&app), Some(0));
    assert_eq!(history(&app), before);
}

#[test]
fn stale_navigation_cannot_move_new_selection_before_an_intervening_ui_update() {
    let fixture = fixture::Fixture::new();
    for reason in 0..5 {
        let (ctx, mut app) = setup(&fixture);
        ready(&mut app, &ctx);
        match reason {
            0 => app.state.selection.clear(),
            1 => app.silence_review.settings.padding_ms += 1,
            2 => app.doc = crate::document::Document::new(app.root_project().clone(), None),
            3 => {
                app.edit("Generated edit", |project| {
                    project.timeline.tracks[0].name = Some("Changed".into());
                    Ok(())
                });
                app.doc.editor.undo();
            }
            _ => {
                app.media.reload_path(app.doc.root_project(), &fixture.path);
            }
        }
        let sentinel = Some((Time::from_millis(20), Time::from_millis(30)));
        app.state.timeline.range = sentinel;
        app.state.playhead = Time::from_seconds(2.0);
        let before = history(&app);
        assert!(!Command::Next.enabled(&app) && !Command::Previous.enabled(&app));
        assert_eq!(nav::selected_result(&app), None);
        navigate(&mut app, Direction::Next);
        Command::Next.execute(&mut app, &ctx);
        Command::Previous.execute(&mut app, &ctx);
        assert_eq!(app.state.timeline.range, sentinel, "reason {reason}");
        assert_eq!(app.state.playhead, Time::from_seconds(2.0));
        assert_eq!(history(&app), before);
        assert_eq!(app.silence_review.phase(), Phase::Stale);
        assert_eq!(app.silence_review.reveal_result, None);
        finish_assets(&mut app, &ctx);
    }
}

#[test]
fn empty_and_unready_results_have_no_navigation_target() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app) = setup(&fixture);
    app.silence_review.settings.minimum_ms = 60_000;
    ready(&mut app, &ctx);
    assert!(app.silence_review.ranges().is_empty());
    let before = history(&app);
    let sentinel = Some((Time::from_millis(20), Time::from_millis(30)));
    for phase in [
        Phase::Ready,
        Phase::Idle,
        Phase::Pending,
        Phase::Cancelled,
        Phase::Failed,
        Phase::Stale,
    ] {
        app.silence_review.phase = phase;
        app.state.timeline.range = sentinel;
        assert!(!Command::Next.enabled(&app) && !Command::Previous.enabled(&app));
        navigate(&mut app, Direction::Next);
        navigate(&mut app, Direction::Previous);
        assert_eq!(app.state.timeline.range, sentinel);
        assert_eq!(history(&app), before);
    }
}

#[test]
fn navigation_uses_focused_group_time_and_cannot_cross_the_scope_boundary() {
    let fixture = fixture::Fixture::new();
    let (ctx, mut app) = setup(&fixture);
    let child = app.state.selection[0];
    let mut project = app.root_project().clone();
    let inner = std::mem::take(&mut project.timeline);
    project.timeline.add_track(0);
    let group = project
        .timeline
        .insert_clip(
            0,
            ct_model::Clip::new(
                Time::from_seconds(30.0),
                Time::from_seconds(6.0),
                ct_model::ClipSource::Group(Box::new(ct_model::Group::new(inner))),
                Time::ZERO,
                Some(Time::from_seconds(6.0)),
            ),
        )
        .unwrap();
    app.doc = crate::document::Document::new(project, None);
    app.state.selection = vec![group];
    let sentinel = Some((Time::from_seconds(8.0), Time::from_seconds(9.0)));
    app.state.timeline.range = sentinel;
    crate::ui::groups::open(&mut app, group);
    app.state.selection = vec![child];
    ready(&mut app, &ctx);
    let before = history(&app);
    navigate(&mut app, Direction::Next);
    assert_eq!(app.state.playhead, Time::from_seconds(5.0));
    navigate(&mut app, Direction::Next);
    assert_eq!(app.state.playhead, Time::from_millis(5_800));
    assert_eq!(history(&app), before);
    crate::ui::groups::navigate(&mut app, vec![]);
    assert_eq!(app.state.timeline.range, sentinel);
    let before = history(&app);
    navigate(&mut app, Direction::Previous);
    assert_eq!(app.state.timeline.range, sentinel);
    assert_eq!(history(&app), before);
}

mod narrow;
