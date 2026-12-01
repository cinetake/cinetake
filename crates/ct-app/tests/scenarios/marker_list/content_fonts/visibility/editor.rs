use super::*;

pub(super) fn run() {
    host_fonts();
    let mut h = fresh();
    let fixture = Fixture::install(&mut h, 64);
    let address = fixture.address(0);
    rename(
        &mut h,
        &address,
        Time::from_seconds(9.0),
        "ASCII editor geometry",
    );
    ct_app::ui::markers::open_clip(app(&mut h), fixture.clip, fixture.markers[0]);
    h.remove_cursor();
    settle(&mut h);
    let field = tr("marker-label");
    let visible = h.get_by_role_and_label(Role::TextInput, &field).rect();
    assert!(painted_text(&h, "ASCII editor geometry", visible));
    // The non-scrolling window retains its rows and selected editor when the
    // viewport becomes shorter. Establish the real offscreen rect with ASCII
    // before inserting any CJK; a layout mismatch is a fixture failure.
    h.set_size(egui::vec2(1440.0, 260.0));
    settle(&mut h);
    let hidden = h.get_by_role_and_label(Role::TextInput, &field).rect();
    let viewport = h.ctx.viewport_rect();
    assert!(
        hidden.top() >= viewport.bottom() && !viewport.intersects(hidden),
        "fixture must fully clip the actual selected editor below the viewport: {hidden:?}, {viewport:?}"
    );
    assert!(!painted_text(&h, "ASCII editor geometry", viewport));
    assert_unloaded(&h, "ASCII clipped-editor geometry preparation");
    rename(&mut h, &address, Time::from_seconds(9.0), CJK);
    let before = Snapshot::take(&mut h);
    settle(&mut h);
    let hidden = h.get_by_role_and_label(Role::TextInput, &field).rect();
    assert!(
        hidden.top() >= h.ctx.viewport_rect().bottom() && !h.ctx.viewport_rect().intersects(hidden)
    );
    assert_eq!(
        h.get_by_role_and_label(Role::TextInput, &field)
            .value()
            .as_deref(),
        Some(CJK)
    );
    assert!(!painted_text(&h, CJK, h.ctx.viewport_rect()));
    assert!(
        app(&mut h)
            .project()
            .timeline
            .resolved_markers()
            .iter()
            .all(|m| m.address != address)
    );
    assert_unloaded(
        &h,
        "fully clipped selected marker editor must not request optional fonts",
    );
    before.assert_same(&mut h);
    h.set_size(egui::vec2(1440.0, 900.0));
    settle(&mut h);
    let shown = h.get_by_role_and_label(Role::TextInput, &field).rect();
    assert!(
        h.ctx.viewport_rect().contains_rect(shown) && painted_text(&h, CJK, shown),
        "restoring the viewport must actually reveal the same selected editor"
    );
    glyphs(&h, "the selected marker editor after visible reveal");
    before.assert_same(&mut h);
    assert_eq!(app(&mut h).state.markers.selected.as_ref(), Some(&address));
    assert_eq!(
        fixture.marker(&mut h, &address),
        (Time::from_seconds(9.0), CJK.to_owned())
    );
}
