use super::*;

pub(super) fn run() {
    // Reuse the measured ASCII-first heading setup, already exercised by the
    // independent heading-only test. No new panel-size assumption is introduced.
    let (mut h, id) = heading::clipped_ascii();
    let content = format!("ASCII geometry\n{CJK}");
    text(&mut h, id, &content, None);
    let before = Snapshot::of(app(&mut h));
    settle(&mut h);
    let heading = visible(&h, "ASCII geometry");
    assert_eq!(
        heading.len(),
        1,
        "the only visible annotation heading stays ASCII"
    );
    let field = h.get_by_role(Role::MultilineTextInput);
    assert_eq!(field.value().as_deref(), Some(content.as_str()));
    assert!(
        field.rect().top() >= heading[0].1.bottom(),
        "selected annotation editor must be wholly below its properties clip"
    );
    assert!(visible(&h, &content).is_empty());
    assert!(
        h.query_by_role_and_label(Role::Button, &label("ASCII geometry"))
            .is_none()
    );
    demand(
        &h,
        false,
        "fully clipped annotation editor must not request optional fonts",
    );
    before.check(app(&mut h));

    h.get_by_role(Role::MultilineTextInput).scroll_to_me();
    settle(&mut h);
    let field = h.get_by_role(Role::MultilineTextInput);
    let area = field.rect();
    assert_eq!(field.value().as_deref(), Some(content.as_str()));
    assert!(area.is_positive() && h.ctx.viewport_rect().contains_rect(area));
    assert!(
        painted(&h, &content, area),
        "the real scrolled editor must paint its CJK second line"
    );
    demand(
        &h,
        true,
        "revealed annotation editor must request installed glyphs",
    );
    before.check(app(&mut h));
}
