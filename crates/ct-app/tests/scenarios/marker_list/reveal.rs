use super::*;

pub(super) fn run() {
    let mut h = fresh();
    let fixture = Fixture::install(&mut h, 256);
    ct_app::ui::markers::open(app(&mut h));
    h.run_idle();
    let before = Snapshot::take(&mut h);
    for (address, at) in [
        (fixture.address(200), Fixture::time(200)),
        (fixture.nested.clone(), fixture.nested_time),
    ] {
        let row = fixture.row_label(&mut h, &address);
        assert!(
            painted_row(&h, &row).is_none(),
            "target begins outside marker-list viewport"
        );
        focus(&mut h, at);
        let flag = fixture.flag_label(&mut h, &address);
        let area = h.get_by_role_and_label(Role::Button, &flag).rect();
        assert!(
            area.is_positive() && h.ctx.viewport_rect().contains_rect(area),
            "actual target flag must be visible"
        );
        h.get_by_role_and_label(Role::Button, &flag).click();
        h.run_idle();
        assert_eq!(app(&mut h).state.markers.selected.as_ref(), Some(&address));
        assert_eq!(app(&mut h).state.playhead, at);
        let shown = painted_row(&h, &row)
            .expect("a real late marker flag selection must reveal its full-address list row");
        assert!(shown.height() > 10.0);
        before.assert_same(&mut h);
        app(&mut h).state.playhead = Time(1);
        h.run_idle();
        h.get_by_role_and_label(Role::Button, &row).click();
        h.run_idle();
        assert_eq!(
            app(&mut h).state.playhead,
            at,
            "revealed list row must actually be clickable"
        );
        assert_eq!(app(&mut h).state.markers.selected.as_ref(), Some(&address));
        let scroll_point = painted_row(&h, &row).unwrap().center();
        wheel(&mut h, scroll_point, 900.0);
        assert!(
            painted_row(&h, &row).is_none(),
            "manual scrolling must be able to leave the selected marker"
        );
        assert!(
            any_painted_row(&h),
            "manual scrolling keeps actual other rows visible"
        );
        h.remove_cursor();
        for _ in 0..3 {
            h.step();
        }
        h.run_idle();
        assert!(
            painted_row(&h, &row).is_none(),
            "idle paint must not rearm marker selection reveal"
        );
        assert_eq!(app(&mut h).state.markers.selected.as_ref(), Some(&address));
        assert!((1..=32).contains(&row_count(&h)));
        before.assert_same(&mut h);
    }
}
