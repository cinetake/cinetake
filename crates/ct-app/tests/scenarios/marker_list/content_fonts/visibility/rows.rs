use super::*;

pub(super) fn later_line() {
    host_fonts();
    for properties in [false, true] {
        let mut h = fresh();
        let fixture = Fixture::install(&mut h, 3);
        let address = fixture.address(0);
        let text = format!("ASCII first line\n{CJK}");
        rename(&mut h, &address, Time::from_seconds(10.0), &text);
        h.remove_cursor();
        if properties {
            show_properties(&mut h, &fixture);
        } else {
            ct_app::ui::markers::open(app(&mut h));
            settle(&mut h);
        }
        let full = if properties {
            properties_label(&mut h, &fixture, &address)
        } else {
            fixture.row_label(&mut h, &address)
        };
        h.get_by_role_and_label(Role::Button, &full).scroll_to_me();
        settle(&mut h);
        let row = h.get_by_role_and_label(Role::Button, &full).rect();
        let shown = full.lines().next().unwrap();
        let clip = clip_of(&h, shown);
        assert!(
            clip.contains_rect(row.shrink(0.5)),
            "actual ASCII first-line row must be wholly inside its list clip"
        );
        assert!(painted_text(&h, shown, row));
        assert!(!painted_text(&h, &full, h.ctx.viewport_rect()));
        assert!(!painted_text(&h, CJK, h.ctx.viewport_rect()));
        assert!(
            app(&mut h).state.markers.selected.is_none(),
            "no selected label editor may supply the font"
        );
        assert_unloaded(
            &h,
            "a visible ASCII marker first line must not scan its undisplayed CJK second line",
        );
        let before = Snapshot::take(&mut h);
        h.hover_at(row.center());
        for _ in 0..6 {
            h.step();
        }
        assert!(
            painted_text(&h, &full, h.ctx.viewport_rect()),
            "the actual opened row tooltip must now paint the complete multiline label"
        );
        glyphs(&h, "the opened complete marker row tooltip");
        before.assert_same(&mut h);
        assert_eq!(
            fixture.marker(&mut h, &address),
            (Time::from_seconds(10.0), text)
        );
        assert!(app(&mut h).state.markers.selected.is_none());
    }
}

pub(super) fn collapsed_properties() {
    host_fonts();
    let mut h = fresh();
    let fixture = Fixture::install(&mut h, 3);
    let address = fixture.address(0);
    show_properties(&mut h, &fixture);
    let ascii = properties_label(&mut h, &fixture, &address);
    h.get_by_role_and_label(Role::Button, &ascii).scroll_to_me();
    settle(&mut h);
    assert!(
        painted_row(&h, &ascii).is_some(),
        "the real Properties header begins expanded with ASCII metadata"
    );
    let heading = tr("marker-clip-list");
    h.get_by_role_and_label(Role::Button, &heading).click();
    h.remove_cursor();
    settle(&mut h);
    assert!(
        h.query_by_role_and_label(Role::Button, &ascii).is_none(),
        "the actual header click must remove its row widgets"
    );
    let header = h.get_by_role_and_label(Role::Button, &heading).rect();
    assert!(
        painted_text(&h, &heading, header),
        "the collapsed header itself remains visible"
    );
    rename(&mut h, &address, Time::from_seconds(10.0), CJK);
    let before = Snapshot::take(&mut h);
    settle(&mut h);
    let full = properties_label(&mut h, &fixture, &address);
    assert!(h.query_by_role_and_label(Role::Button, &full).is_none());
    assert!(!painted_text(&h, CJK, h.ctx.viewport_rect()));
    assert_unloaded(
        &h,
        "closed marker Properties must not inspect hidden label payload",
    );
    before.assert_same(&mut h);
    h.get_by_role_and_label(Role::Button, &heading).click();
    h.remove_cursor();
    settle(&mut h);
    h.get_by_role_and_label(Role::Button, &full).scroll_to_me();
    settle(&mut h);
    assert!(
        painted_row(&h, &full).is_some(),
        "the same Properties point must now be visibly presented"
    );
    glyphs(&h, "opening actual marker Properties");
    before.assert_same(&mut h);
    assert_eq!(
        fixture.marker(&mut h, &address),
        (Time::from_seconds(10.0), CJK.to_owned())
    );
    assert!(!app(&mut h).state.markers.open);
    assert!(app(&mut h).state.markers.selected.is_none());
}
