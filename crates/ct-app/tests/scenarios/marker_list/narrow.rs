//! Actual marker-window resize, full accessible Unicode text and bounded rows.
use super::*;

pub(super) fn run() {
    let mut h = fresh();
    let fixture = Fixture::install(&mut h, 64);
    let target = fixture.address(1);
    let text = "Größe – Источник α · Detailed source marker / Метка источника · ".repeat(8);
    app(&mut h)
        .edit("Unicode marker fixture", |project| {
            project.timeline.set_clip_marker(
                fixture.clip,
                fixture.markers[1],
                Time::from_seconds(12.0),
                text.clone(),
            )
        })
        .unwrap();
    focus(&mut h, Time::from_seconds(2.0));
    let flag = fixture.flag_label(&mut h, &target);
    h.get_by_role_and_label(Role::Button, &flag).click();
    h.run_idle();
    let before = Snapshot::take(&mut h);
    let original = fixture.marker(&mut h, &target);
    let first = window(&h);
    let from = egui::pos2(first.right() - 1.0, first.center().y);
    drag_between(&mut h, from, from + egui::vec2(220.0, 0.0));
    h.run_idle();
    let wide = window(&h);
    assert!(
        wide.width() > first.width() + 100.0,
        "the actual marker window must enlarge: {first:?} -> {wide:?}"
    );
    let from = egui::pos2(wide.right() - 1.0, wide.center().y);
    drag_between(&mut h, from, from - egui::vec2(260.0, 0.0));
    h.run_idle();
    let narrow = window(&h);
    assert!(
        narrow.width() < wide.width() - 100.0 && narrow.width() <= 550.0,
        "the actual resize must produce a narrow marker window: {wide:?} -> {narrow:?}"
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
            let label = fixture.row_label(&mut h, &target);
            h.get_by_role_and_label(Role::Button, &label).scroll_to_me();
            h.run_idle();
            let row = painted_row(&h, &label).expect(
                "the selected long Unicode row must be genuinely painted and wholly clipped",
            );
            assert!(
                row.height() <= 40.0,
                "{suffix}/{ppp}: fixed row pitch: {row:?}"
            );
            assert!(
                window(&h).contains_rect(row),
                "{suffix}/{ppp}: row stays inside its window"
            );
            h.get_by_role_and_label(Role::Button, &label).click();
            h.run_idle();
            assert_eq!(app(&mut h).state.markers.selected.as_ref(), Some(&target));
            assert_eq!(
                h.get_by_role_and_label(Role::Button, &label)
                    .accesskit_node()
                    .toggled(),
                Some(egui::accesskit::Toggled::True)
            );
            assert!((1..=32).contains(&row_count(&h)));
            assert_eq!(
                fixture.marker(&mut h, &target),
                original,
                "truncation must preserve full Unicode label and original source time"
            );
            before.assert_same(&mut h);
        }
        screenshot(&mut h, &format!("phase13-marker-list-narrow-{suffix}"));
    }
}

fn window(h: &Ui) -> Rect {
    h.ctx
        .memory(|memory| memory.area_rect(egui::Id::new("marker_editor")))
        .expect("the actual Marker window exists")
}
