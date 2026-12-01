//! A visible disabled field must supply its own content font without a list row.
use super::*;

pub(super) fn run() {
    host_fonts();
    let mut h = fresh();
    let fixture = Fixture::install(&mut h, 3);
    let address = fixture.address(0);
    rename(&mut h, &address, Time::from_seconds(9.0), CJK);
    app(&mut h)
        .edit("Lock generated marker owner", |project| {
            let owner = project.timeline.find(fixture.clip).unwrap().track;
            project.timeline.tracks[owner].locked = true;
            Ok(())
        })
        .unwrap();
    assert_unloaded(&h, "unpainted locked marker setup");
    ct_app::ui::markers::open_clip(app(&mut h), fixture.clip, fixture.markers[0]);
    h.remove_cursor();
    let before = Snapshot::take(&mut h);
    settle(&mut h);
    assert!(
        app(&mut h)
            .project()
            .timeline
            .resolved_markers()
            .iter()
            .all(|marker| marker.address != address),
        "source9 before trim10 has no list row or flag to supply fonts"
    );
    assert!(!app(&mut h).settings.show_properties);
    assert!(!ct_app::ui::markers::editable(app(&mut h), &address));
    let label = tr("marker-label");
    let field = h.get_by_role_and_label(Role::TextInput, &label);
    let rect = field.rect();
    assert!(field.accesskit_node().is_disabled());
    assert_eq!(field.value().as_deref(), Some(CJK));
    assert!(rect.is_positive() && h.ctx.viewport_rect().contains_rect(rect));
    assert!(
        painted_text(&h, CJK, rect),
        "the actual disabled marker TextInput must paint its CJK content"
    );
    before.assert_same(&mut h);
    assert_eq!(app(&mut h).state.markers.selected.as_ref(), Some(&address));
    assert_eq!(
        fixture.marker(&mut h, &address),
        (Time::from_seconds(9.0), CJK.to_owned())
    );
    glyphs(&h, "visible disabled marker editor");
}
