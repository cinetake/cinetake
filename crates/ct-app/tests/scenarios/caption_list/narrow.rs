use super::*;

pub(super) fn run() {
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.run_idle();
    let fixture = Fixture::install(&mut h);
    let before = Snapshot::take(&mut h);
    let original = fixture.cue(&mut h, TARGET);
    let drawer = panel(&h);
    let from = egui::pos2(drawer.right() - 1.0, drawer.center().y);
    drag_between(&mut h, from, from + egui::vec2(100.0, 0.0));
    h.run_idle();
    let wide = panel(&h);
    assert!(
        wide.width() >= 370.0,
        "the real splitter must enlarge the drawer"
    );
    let from = egui::pos2(wide.right() - 1.0, wide.center().y);
    drag_between(&mut h, from, from - egui::vec2(180.0, 0.0));
    h.run_idle();
    assert!(
        panel(&h).width() < wide.width() - 50.0 && panel(&h).width() <= 280.0,
        "the actual drawer splitter must create a narrow view: before {wide:?}, after {:?}",
        panel(&h)
    );

    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        for ppp in [1.0, 1.5, 2.0] {
            h.set_pixels_per_point(ppp);
            h.step();
            h.set_size(egui::vec2(1440.0, 900.0));
            h.run_idle();
            focus_lane(&mut h, TARGET);
            for index in [TARGET + 1, TARGET] {
                let lane = fixture.lane_label(&mut h, index);
                h.get_by_role_and_label(Role::Button, &lane).click();
                h.run_idle();
                assert_eq!(
                    app(&mut h).state.timeline.captions.selected,
                    Some(fixture.ids[index])
                );
            }
            let label = fixture.row_label(&mut h, TARGET);
            h.get_by_role_and_label(Role::Button, &label).scroll_to_me();
            h.run_idle();
            let row = painted_row(&h, &label).expect("selected Unicode row must be wholly visible");
            assert!(
                row.height() <= 40.0,
                "{suffix}/{ppp}: long text must not create a tall virtual row: {row:?}"
            );
            assert!(
                panel(&h).contains_rect(row),
                "{suffix}/{ppp}: the row must fit the narrow drawer"
            );
            assert_eq!(
                h.get_by_role_and_label(Role::Button, &label)
                    .accesskit_node()
                    .toggled(),
                Some(egui::accesskit::Toggled::True),
            );
            assert!((1..=32).contains(&row_count(&h)));
            assert_eq!(
                fixture.cue(&mut h, TARGET),
                original,
                "visual truncation must not alter imported text, timing, settings or fade"
            );
            before.assert_same(&mut h);
        }
        screenshot(&mut h, &format!("phase13-caption-list-narrow-{suffix}"));
    }
    fixture.assert_import(&mut h);
}

fn panel(h: &Harness<'static, Option<EditorApp>>) -> Rect {
    egui::containers::panel::PanelState::load(&h.ctx, egui::Id::new("tool_drawer"))
        .expect("the real Captions drawer exists")
        .outer_rect
}
