use super::*;
use ct_app::ui::timeline::{MAX_PIXELS_PER_SECOND, MIN_PIXELS_PER_SECOND};

pub(super) fn flow() {
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    install(&mut h);
    for ppp in [1.0, 1.25, 1.5, 2.0] {
        h.set_pixels_per_point(ppp);
        h.step();
        h.set_size(egui::vec2(1440.0, 900.0));
        h.run_idle();
        for (zoom, start, scroll, delta) in [
            (MIN_PIXELS_PER_SECOND, Time::from_seconds(40.0), 0.0, 40.0),
            (MAX_PIXELS_PER_SECOND, Time::from_seconds(2.0), 1.99, 200.0),
        ] {
            let pair = (start, start + Time(1));
            configure(&mut h, pair, zoom, scroll);
            let snapshot = Snapshot::take(&mut h);
            distinct(&h);
            move_edge(&mut h, false, delta);
            let after = app(&mut h).state.timeline.range.unwrap();
            assert_eq!(after.0, pair.0, "fixed start at DPI {ppp}, zoom {zoom}");
            assert!(
                after.1 > pair.1,
                "End must remain reachable for a subpixel range"
            );
            snapshot.assert_unchanged(&mut h);
            configure(&mut h, pair, zoom, scroll);
            move_edge(
                &mut h,
                true,
                if zoom == MIN_PIXELS_PER_SECOND {
                    -12.0
                } else {
                    -200.0
                },
            );
            let after = app(&mut h).state.timeline.range.unwrap();
            assert!(
                after.0 < pair.0,
                "Start must remain independently reachable"
            );
            assert_eq!(after.1, pair.1);
            snapshot.assert_unchanged(&mut h);
        }
        // Both handles can be acquired when their exact times share the left
        // viewport edge, including a one-tick range at zero.
        let zero = (Time::ZERO, Time(1));
        configure(&mut h, zero, 150.0, 0.0);
        distinct(&h);
        screenshot(
            &mut h,
            &format!("phase13-range-handles-subpixel-{}", (ppp * 100.0) as u32),
        );
        let snapshot = Snapshot::take(&mut h);
        move_edge(&mut h, true, 60.0);
        assert_eq!(
            app(&mut h).state.timeline.range,
            Some(zero),
            "crossing at zero clamps to one tick"
        );
        move_edge(&mut h, false, 60.0);
        assert_eq!(
            app(&mut h).state.timeline.range,
            Some((Time::ZERO, Time::from_millis(400)))
        );
        snapshot.assert_unchanged(&mut h);

        crossing(&mut h);
    }
    snapping(&mut h);
    viewport_edges(&mut h);
}

fn distinct(h: &Harness<'static, Option<EditorApp>>) {
    let start = grip(h, true);
    let end = grip(h, false);
    assert!(start.is_positive() && end.is_positive());
    assert!(
        !start.contains(end.center()) && !end.contains(start.center()),
        "independently hittable centers even for subpixel endpoints: {start:?}, {end:?}"
    );
}

fn crossing(h: &mut Harness<'static, Option<EditorApp>>) {
    let pair = (
        Time::from_seconds(1.0) + Time(1),
        Time::from_seconds(2.0) + Time(1),
    );
    configure(h, pair, 150.0, 0.0);
    let snapshot = Snapshot::take(h);
    move_edge(h, true, 225.0);
    assert_eq!(
        app(h).state.timeline.range,
        Some((pair.1 - Time(1), pair.1))
    );
    snapshot.assert_unchanged(h);
    configure(h, pair, 150.0, 0.0);
    move_edge(h, false, -225.0);
    assert_eq!(
        app(h).state.timeline.range,
        Some((pair.0, pair.0 + Time(1)))
    );
    snapshot.assert_unchanged(h);
}

fn snapping(h: &mut Harness<'static, Option<EditorApp>>) {
    h.set_pixels_per_point(1.0);
    h.step();
    h.set_size(egui::vec2(1440.0, 900.0));
    let marker = Time::from_millis(2_137);
    app(h)
        .edit("Generated marker", |p| {
            p.timeline.add_marker(marker, "Range snap target");
            Ok(())
        })
        .unwrap();
    let pair = (Time::from_seconds(1.0), Time::from_seconds(4.0) + Time(1));
    configure(h, pair, 150.0, 0.0);
    let snapshot = Snapshot::take(h);
    app(h).state.timeline.snapping = true;
    // The adjusted boundary is three logical points away from the marker; the
    // marker itself is deliberately not on the frame grid.
    move_edge(h, true, 150.0 * 1.137 + 3.0);
    assert_eq!(app(h).state.timeline.range, Some((marker, pair.1)));
    snapshot.assert_unchanged(h);
    configure(h, pair, 150.0, 0.0);
    move_edge(h, true, 150.0 * 1.137);
    let frame_64 = app(h).frame_rate().time_of_frame(64);
    assert_eq!(app(h).state.timeline.range, Some((frame_64, pair.1)));
    snapshot.assert_unchanged(h);

    // Existing clip edges remain snap targets; locking/magnetic policy never
    // turns this runtime selection change into a clip edit.
    app(h)
        .edit("Generated locked magnetic track", |p| {
            p.timeline.tracks[0].locked = true;
            p.timeline.tracks[1].magnetic = true;
            Ok(())
        })
        .unwrap();
    configure(
        h,
        (Time::from_seconds(3.0), Time::from_seconds(7.0)),
        100.0,
        0.0,
    );
    let snapshot = Snapshot::take(h);
    app(h).state.timeline.snapping = true;
    move_edge(h, false, 103.0);
    assert_eq!(
        app(h).state.timeline.range,
        Some((Time::from_seconds(3.0), Time::from_seconds(8.0)))
    );
    snapshot.assert_unchanged(h);
}

fn viewport_edges(h: &mut Harness<'static, Option<EditorApp>>) {
    configure(
        h,
        (Time::from_seconds(4.0), Time::from_seconds(5.0)),
        100.0,
        4.0,
    );
    let snapshot = Snapshot::take(h);
    let left_start = grip(h, true).center();
    press_at(h, left_start);
    let outside = left_start - egui::vec2(40.0, 0.0);
    h.hover_at(outside);
    h.step();
    let first = app(h).state.timeline.range.unwrap().0;
    for _ in 0..2 {
        h.step();
    }
    assert!(
        app(h).state.timeline.range.unwrap().0 < first,
        "a stationary left-edge pointer continues adjusting time as the view scrolls"
    );
    assert!(
        app(h).state.timeline.scroll_seconds < 4.0,
        "held start auto-scrolls left"
    );
    release_at(h, outside);
    assert_eq!(
        app(h).state.timeline.range.unwrap().1,
        Time::from_seconds(5.0)
    );
    snapshot.assert_unchanged(h);

    configure(
        h,
        (Time::from_seconds(4.0), Time::from_seconds(5.0)),
        100.0,
        4.0,
    );
    let left_x = app(h)
        .state
        .timeline
        .screen_pos(Time::from_seconds(4.0), 0, 3)
        .x;
    let right_x = h.ctx.viewport_rect().right() - 32.0;
    let end = Time::from_seconds(4.0 + f64::from((right_x - left_x) / 100.0));
    app(h).state.timeline.range = Some((Time::from_seconds(4.0) + Time(1), end));
    h.run_idle();
    let press = grip(h, false).center();
    press_at(h, press);
    let outside = egui::pos2(h.ctx.viewport_rect().right() + 5.0, press.y);
    h.hover_at(outside);
    h.step();
    let first = app(h).state.timeline.range.unwrap().1;
    for _ in 0..2 {
        h.step();
    }
    assert!(
        app(h).state.timeline.range.unwrap().1 > first,
        "a stationary right-edge pointer continues adjusting time as the view scrolls"
    );
    assert!(
        app(h).state.timeline.scroll_seconds > 4.0,
        "held end auto-scrolls right"
    );
    release_at(h, outside);
    assert_eq!(
        app(h).state.timeline.range.unwrap().0,
        Time::from_seconds(4.0) + Time(1)
    );
    snapshot.assert_unchanged(h);
    right_pair(h, end);
}

fn right_pair(h: &mut Harness<'static, Option<EditorApp>>, end: Time) {
    let pair = (end - Time(1), end);
    configure(h, pair, 100.0, 4.0);
    distinct(h);
    let snapshot = Snapshot::take(h);
    screenshot(h, "phase13-range-handles-subpixel-right-en");
    move_edge(h, true, -40.0);
    assert!(app(h).state.timeline.range.unwrap().0 < pair.0);
    assert_eq!(app(h).state.timeline.range.unwrap().1, pair.1);
    snapshot.assert_unchanged(h);
    configure(h, pair, 100.0, 4.0);
    move_edge(h, false, 8.0);
    assert_eq!(app(h).state.timeline.range.unwrap().0, pair.0);
    assert!(app(h).state.timeline.range.unwrap().1 > pair.1);
    snapshot.assert_unchanged(h);
}
