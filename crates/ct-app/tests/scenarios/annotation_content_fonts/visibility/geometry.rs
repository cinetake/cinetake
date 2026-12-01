use super::*;

pub(super) fn run() {
    for (narrow, pixels_per_point) in [(false, 1.0), (true, 1.0), (false, 1.5), (true, 1.5)] {
        let mut h = fresh();
        h.set_pixels_per_point(pixels_per_point);
        h.step();
        h.set_size(egui::vec2(1440.0, 900.0));
        h.run_idle();
        let duration = if narrow {
            Time::from_millis(100)
        } else {
            Time::from_seconds(200.0)
        };
        let id = ascii_clip(&mut h, Time::ZERO, duration);
        view(&mut h, 120.0, if narrow { 0.0 } else { 100.0 });
        text(&mut h, id, CJK, None);
        let before = Snapshot::of(app(&mut h));
        settle(&mut h);
        let body = h.get_by_role_and_label(Role::Button, &label(CJK)).rect();
        assert!(
            body.is_positive() && h.ctx.viewport_rect().intersects(body),
            "annotation body must remain interactive"
        );
        if narrow {
            assert!(body.width() <= 24.0, "actual narrow body: {body:?}");
        }
        assert!(
            visible(&h, CJK).is_empty(),
            "no annotation label pixels may be visible"
        );
        demand(
            &h,
            false,
            if narrow {
                "unpainted narrow annotation label must stay lazy"
            } else {
                "offscreen long annotation label must stay lazy"
            },
        );
        before.check(app(&mut h));
        // Reveal without touching the document. For the long clip the anchor is
        // still left of the viewport, but part of the actual label is visible.
        view(
            &mut h,
            if narrow { 1200.0 } else { 120.0 },
            if narrow { 0.0 } else { 0.12 },
        );
        settle(&mut h);
        let visible = visible(&h, CJK);
        assert_eq!(visible.len(), 1);
        if !narrow {
            assert!(
                visible[0].0.left() < visible[0].1.left(),
                "positive case keeps the label anchor offscreen"
            );
            assert!(
                visible[0].0.right() > visible[0].1.left(),
                "label tail actually intersects its clip"
            );
        }
        demand(
            &h,
            true,
            "actual annotation label reveal loads installed glyphs",
        );
        before.check(app(&mut h));
    }
}
