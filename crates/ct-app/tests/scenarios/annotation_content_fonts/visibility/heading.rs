use super::*;

pub(super) fn clipped_ascii() -> (Ui, ClipId) {
    let mut h = fresh();
    let id = ascii_clip(&mut h, Time::from_seconds(100.0), Time::from_seconds(3.0));
    app(&mut h).settings.show_properties = true;
    app(&mut h).state.selection = vec![id];
    h.set_size(egui::vec2(1440.0, 700.0));
    h.run_idle();
    view(&mut h, 120.0, 0.0);
    // Establish the real heading/editor clip with ASCII, so intermediate layout
    // cannot prime optional fonts before the isolated heading probe.
    for _ in 0..6 {
        let heading = visible(&h, "ASCII geometry");
        let (_, clip) = heading
            .into_iter()
            .min_by(|a, b| a.0.top().total_cmp(&b.0.top()))
            .expect("the properties heading remains visible during ASCII geometry setup");
        let field = h.get_by_role(Role::MultilineTextInput).rect();
        if field.top() >= clip.bottom() {
            break;
        }
        let panel =
            egui::containers::panel::PanelState::load(&h.ctx, egui::Id::new("timeline")).unwrap();
        let splitter = egui::pos2(panel.outer_rect.center().x, panel.outer_rect.top() + 1.0);
        drag_between(&mut h, splitter, splitter - egui::vec2(0.0, 70.0));
        h.run_idle();
    }
    let heading = visible(&h, "ASCII geometry");
    assert_eq!(heading.len(), 1);
    let field = h.get_by_role(Role::MultilineTextInput).rect();
    assert!(
        field.top() >= heading[0].1.bottom(),
        "ASCII editor must be wholly below properties clip: {field:?}, {:?}",
        heading[0]
    );
    assert!(
        h.query_by_role_and_label(Role::Button, &label("ASCII geometry"))
            .is_none(),
        "timeline annotation is offscreen"
    );
    demand(&h, false, "ASCII-only geometry setup stays lazy");
    (h, id)
}

pub(super) fn run() {
    let (mut h, id) = clipped_ascii();
    text(&mut h, id, CJK, None);
    let before = Snapshot::of(app(&mut h));
    settle(&mut h);
    let heading = visible(&h, CJK);
    assert_eq!(
        heading.len(),
        1,
        "exactly the annotation-derived heading paints CJK"
    );
    let field = h.get_by_role(Role::MultilineTextInput);
    assert_eq!(field.value().as_deref(), Some(CJK));
    assert!(
        field.rect().top() >= heading[0].1.bottom(),
        "CJK editor remains wholly clipped"
    );
    assert!(
        h.query_by_role_and_label(Role::Button, &label(CJK))
            .is_none()
    );
    before.check(app(&mut h));
    demand(
        &h,
        true,
        "visible annotation heading alone must request installed glyphs",
    );
    screenshot(&mut h, "phase13-annotation-heading-font-en");
}
