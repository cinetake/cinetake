use super::*;

pub(super) fn editor() {
    let (mut h, id) = fresh(true);
    app(&mut h).state.selection = vec![id];
    app(&mut h).settings.show_properties = true;
    h.run_idle();
    let label = ct_i18n::tr("group-name");
    // Scroll the real inspector: heading out, name editor still visible. Establish
    // this while ASCII so an alternative font trigger cannot mask the editor.
    for _ in 0..5 {
        let field = h.get_by_role_and_label(Role::TextInput, &label).rect();
        if !painted_outside(&h, ASCII, field) {
            break;
        }
        h.hover_at(field.center());
        h.step();
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            phase: egui::TouchPhase::Move,
            delta: egui::vec2(0.0, -12.0),
            modifiers: Modifiers::NONE,
        });
        h.step();
        h.remove_cursor();
        h.run_idle();
    }
    let field = h.get_by_role_and_label(Role::TextInput, &label).rect();
    assert!(
        !painted_outside(&h, ASCII, field),
        "fixture: Group heading must be clipped before first input"
    );
    assert!(
        painted(&h, ASCII, field),
        "fixture: real name TextInput remains visible"
    );
    assert!(h.ctx.viewport_rect().contains_rect(field));
    assert!(!missing(&h.ctx).is_empty());
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    h.get_by_role_and_label(Role::TextInput, &label).click();
    h.step();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.event(egui::Event::Text(CJK.into()));
    h.step();
    settle(&mut h);
    let field = h.get_by_role_and_label(Role::TextInput, &label);
    assert_eq!(field.value().as_deref(), Some(CJK));
    assert!(painted(&h, CJK, field.rect()));
    assert!(
        !painted_outside(&h, CJK, field.rect()),
        "fixture: fresh heading must remain clipped after input"
    );
    let mut expected = before.clone();
    let at = expected.timeline.find(id).unwrap();
    expected.timeline.tracks[at.track].clips[at.index].name = Some(CJK.into());
    assert_eq!(app(&mut h).root_project(), &expected);
    assert_eq!(
        app(&mut h).doc.editor.undo_id(),
        undo,
        "actual input is still one open gesture"
    );
    glyphs(&h, "visible Group name editor after first typing");
    app(&mut h).finish_live_edit();
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &expected);
}

pub(super) fn tab() {
    let (mut h, id) = fresh(true);
    ct_app::ui::groups::open(app(&mut h), id);
    h.run_idle();
    ct_app::ui::groups::navigate(app(&mut h), vec![]);
    h.run_idle();
    app(&mut h).state.selection.clear();
    app(&mut h).state.timeline.pixels_per_second = 120.0;
    app(&mut h).state.timeline.scroll_seconds = 0.0;
    h.run_idle();
    assert!(
        app(&mut h).doc.editor.path().is_empty(),
        "root has no group breadcrumbs"
    );
    assert!(!missing(&h.ctx).is_empty());
    set_name(&mut h, id, CJK);
    let snapshot = Snapshot::take(app(&mut h));
    settle(&mut h);
    let label = ct_i18n::tr!("group-tab", name = CJK);
    let tab = h.get_by_role_and_label(Role::Button, &label);
    assert!(h.ctx.viewport_rect().contains_rect(tab.rect()));
    assert!(
        painted(&h, CJK, tab.rect()),
        "actual inactive tab name must paint"
    );
    assert_eq!(
        tab.accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::False)
    );
    assert!(
        h.query_by_role_and_label(Role::TextInput, &ct_i18n::tr("group-name"))
            .is_none()
    );
    let clip_label = ct_i18n::tr!("timeline-clip-name", name = CJK);
    assert!(
        h.query_by_role_and_label(Role::Button, &clip_label)
            .is_none(),
        "offscreen Group has no timeline-name node"
    );
    snapshot.check(app(&mut h));
    glyphs(&h, "visible inactive Group tab at root");
}

pub(super) fn timeline() {
    let (mut h, id) = fresh(false);
    app(&mut h)
        .edit("Present named Color", |p| {
            let at = p.timeline.find(id).unwrap();
            p.timeline.tracks[at.track].clips[at.index].start = Time::from_millis(1000);
            p.timeline.tracks[at.track].clips[at.index].name = Some(CJK.into());
            Ok(())
        })
        .unwrap();
    let snapshot = Snapshot::take(app(&mut h));
    settle(&mut h);
    let label = ct_i18n::tr!("timeline-clip-name", name = CJK);
    let node = h.get_by_role_and_label(Role::Button, &label);
    assert!(h.ctx.viewport_rect().contains_rect(node.rect()));
    assert!(
        painted(&h, CJK, node.rect()),
        "actual Color clip label must paint"
    );
    assert!(h.query_by_role(Role::TextInput).is_none());
    snapshot.check(app(&mut h));
    glyphs(&h, "visible non-Annotation clip name");
}
