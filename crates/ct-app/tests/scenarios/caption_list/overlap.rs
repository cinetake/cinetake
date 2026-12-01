use super::*;

pub(super) fn run() {
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    let fixture = Fixture::install(&mut h);
    let long = app(&mut h)
        .edit("Generated long overlapping cue", |p| {
            Ok(p.timeline.captions.add(
                Time::ZERO,
                Time::from_seconds(600.0),
                "Long cue begins before the viewport".into(),
            ))
        })
        .unwrap();
    focus_lane(&mut h, TARGET);
    let before = Snapshot::take(&mut h);
    let long_label = format!("{}: Long cue begins before the viewport", tr("cap-cue"));
    let long_rect = h.get_by_role_and_label(Role::Button, &long_label).rect();
    let lane_rect = h
        .get_by_role_and_label(Role::Button, &tr("cap-lane"))
        .rect();
    let gap = egui::pos2(lane_rect.left() + 30.0, lane_rect.center().y);
    assert!(long_rect.contains(gap));
    click_at(&mut h, gap);
    assert_eq!(
        app(&mut h).state.timeline.captions.selected,
        Some(long),
        "a long cue beginning before the viewport remains reachable in an uncovered gap"
    );
    before.assert_same(&mut h);

    let short = fixture.lane_label(&mut h, TARGET);
    h.get_by_role_and_label(Role::Button, &short).click();
    h.run_idle();
    assert_eq!(
        app(&mut h).state.timeline.captions.selected,
        Some(fixture.ids[TARGET]),
        "the later painted local cue wins its overlap with the long earlier cue"
    );
    before.assert_same(&mut h);

    let last = app(&mut h)
        .edit("Generated equal-time overlap", |p| {
            Ok(p.timeline.captions.add(
                start(TARGET),
                start(TARGET) + Time::from_seconds(1.0),
                "Last equal-time cue".into(),
            ))
        })
        .unwrap();
    h.run_idle();
    let final_before = Snapshot::take(&mut h);
    let point = h
        .get_by_role_and_label(Role::Button, &short)
        .rect()
        .center();
    click_at(&mut h, point);
    assert_eq!(
        app(&mut h).state.timeline.captions.selected,
        Some(last),
        "stable equal-time paint order determines which actual hit target wins"
    );
    final_before.assert_same(&mut h);
}

fn click_at(h: &mut Harness<'static, Option<EditorApp>>, point: egui::Pos2) {
    h.hover_at(point);
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    h.remove_cursor();
    h.run_idle();
}
