use super::*;

pub(super) fn run() {
    let long_ascii = "A".repeat(40);
    let cases = [
        (
            CJK.to_owned(),
            Some("Explicit ASCII"),
            "Explicit ASCII".to_owned(),
        ),
        (
            format!("ASCII first line\n{CJK}"),
            None,
            "ASCII first line".to_owned(),
        ),
        (
            format!("{long_ascii}{CJK}"),
            None,
            format!("{long_ascii}\u{2026}"),
        ),
    ];
    for (body, custom_name, shown) in cases {
        let mut h = fresh();
        let id = ascii_clip(&mut h, Time::from_seconds(1.0), Time::from_seconds(6.0));
        text(&mut h, id, &body, custom_name);
        let before = Snapshot::of(app(&mut h));
        settle(&mut h);
        let accessible = label(&shown);
        let node = h.get_by_role_and_label(Role::Button, &accessible);
        assert!(node.rect().is_positive() && h.ctx.viewport_rect().contains_rect(node.rect()));
        assert!(
            painted(&h, &shown, node.rect()),
            "the exact displayed ASCII name must paint"
        );
        assert!(h.query_by_role(Role::MultilineTextInput).is_none());
        assert!(visible(&h, CJK).is_empty());
        demand(
            &h,
            false,
            "hidden annotation body must not override the presented timeline name",
        );
        before.check(app(&mut h));
        // Each independent negative context has a positive same-clip reveal.
        text(&mut h, id, CJK, None);
        let revealed = Snapshot::of(app(&mut h));
        settle(&mut h);
        let accessible = label(CJK);
        let node = h.get_by_role_and_label(Role::Button, &accessible);
        assert!(painted(&h, CJK, node.rect()));
        demand(&h, true, "revealed annotation timeline name loads glyphs");
        revealed.check(app(&mut h));
    }
}
