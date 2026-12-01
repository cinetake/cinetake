use super::*;

pub(super) fn run(clip_marker: bool) {
    host_fonts();
    {
        let mut h = fresh();
        let fixture = Fixture::install(&mut h, 3);
        let address = if clip_marker {
            fixture.address(0)
        } else {
            fixture.root_address()
        };
        rename(&mut h, &address, Time::from_seconds(10.0), CJK);
        h.remove_cursor();
        settle(&mut h);
        let flag = fixture.flag_label(&mut h, &address);
        let rect = h.get_by_role_and_label(Role::Button, &flag).rect();
        assert!(
            rect.is_positive() && h.ctx.viewport_rect().contains_rect(rect),
            "the actual icon-only marker flag is visible"
        );
        assert!(!app(&mut h).state.markers.open);
        assert!(!app(&mut h).settings.show_properties);
        assert!(!painted_text(&h, CJK, h.ctx.viewport_rect()));
        assert!(!painted_text(&h, &flag, h.ctx.viewport_rect()));
        assert_unloaded(
            &h,
            "a flag polygon and accessible CJK name without an open tooltip",
        );
        let before = Snapshot::take(&mut h);
        h.hover_at(rect.center());
        // Real bounded hover frames include egui's tooltip delay. This is not an
        // idle/repaint test; the shared font units own scheduling evidence.
        for _ in 0..6 {
            h.step();
        }
        let shown = if clip_marker { &flag } else { CJK };
        assert!(
            painted_text(&h, shown, h.ctx.viewport_rect()),
            "the actual marker tooltip text must be painted before evaluating glyph availability"
        );
        before.assert_same(&mut h);
        glyphs(
            &h,
            if clip_marker {
                "visible clip marker tooltip"
            } else {
                "visible timeline marker tooltip"
            },
        );
        screenshot(
            &mut h,
            if clip_marker {
                "phase13-marker-content-font-clip-tooltip-en"
            } else {
                "phase13-marker-content-font-root-tooltip-en"
            },
        );
    }
}
