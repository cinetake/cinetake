//! Additional isolated content-demand routes; every case starts before CJK paints.
use super::*;

fn wheel(h: &mut H, at: egui::Pos2, delta: egui::Vec2) {
    h.hover_at(at);
    h.step();
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        phase: egui::TouchPhase::Move,
        delta,
        modifiers: Modifiers::NONE,
    });
    h.step();
    h.remove_cursor();
    h.run_idle();
}

fn editor_only() -> (H, ClipId, String) {
    let (mut h, id) = fresh(true);
    app(&mut h).state.selection = vec![id];
    app(&mut h).settings.show_properties = true;
    h.run_idle();
    let label = ct_i18n::tr("group-name");
    // Same real ASCII-first geometry as the executed original first-typing test.
    for _ in 0..5 {
        let field = h.get_by_role_and_label(Role::TextInput, &label).rect();
        if !painted_outside(&h, ASCII, field) {
            break;
        }
        wheel(&mut h, field.center(), egui::vec2(0.0, -12.0));
    }
    let field = h.get_by_role_and_label(Role::TextInput, &label).rect();
    assert!(
        !painted_outside(&h, ASCII, field),
        "fixture: no Group heading beside editor"
    );
    assert!(painted(&h, ASCII, field) && h.ctx.viewport_rect().contains_rect(field));
    assert!(
        !missing(&h.ctx).is_empty(),
        "ASCII setup cannot prime optional fonts"
    );
    (h, id, label)
}

pub(super) fn paste() {
    let (mut h, id, label) = editor_only();
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    h.get_by_role_and_label(Role::TextInput, &label).click();
    h.step();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.event(egui::Event::Paste(CJK.into()));
    h.step();
    settle(&mut h);
    let field = h.get_by_role_and_label(Role::TextInput, &label);
    assert_eq!(field.value().as_deref(), Some(CJK));
    assert!(painted(&h, CJK, field.rect()) && !painted_outside(&h, CJK, field.rect()));
    let mut expected = before.clone();
    let at = expected.timeline.find(id).unwrap();
    expected.timeline.tracks[at.track].clips[at.index].name = Some(CJK.into());
    assert_eq!(app(&mut h).root_project(), &expected);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    glyphs(
        &h,
        "visible Group name editor after independent first Paste",
    );
    app(&mut h).finish_live_edit();
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &expected);
}

pub(super) fn disabled() {
    let (mut h, id, label) = editor_only();
    app(&mut h)
        .edit("Generated read-only name", |p| {
            let at = p.timeline.find(id).unwrap();
            p.timeline.tracks[at.track].locked = true;
            p.timeline.tracks[at.track].clips[at.index].name = Some(CJK.into());
            Ok(())
        })
        .unwrap();
    let before = Snapshot::take(app(&mut h));
    settle(&mut h);
    let field = h.get_by_role_and_label(Role::TextInput, &label);
    assert!(field.accesskit_node().is_disabled());
    assert_eq!(field.value().as_deref(), Some(CJK));
    assert!(painted(&h, CJK, field.rect()) && !painted_outside(&h, CJK, field.rect()));
    before.check(app(&mut h));
    glyphs(&h, "visible disabled Group name editor");
}

pub(super) fn heading() {
    // A named Color has no Group/annotation TextEdit: only the shared heading can
    // request these characters. Its actual clip is wholly outside the timeline.
    let (mut h, id) = fresh(false);
    app(&mut h).state.selection = vec![id];
    app(&mut h).settings.show_properties = true;
    h.run_idle();
    let heading = h.get_by_role_and_label(Role::Label, ASCII).rect();
    assert!(painted(&h, ASCII, heading));
    assert!(h.query_by_role(Role::TextInput).is_none());
    set_name(&mut h, id, CJK);
    let before = Snapshot::take(app(&mut h));
    settle(&mut h);
    let heading = h.get_by_role_and_label(Role::Label, CJK).rect();
    assert!(painted(&h, CJK, heading));
    assert!(
        !painted_outside(&h, CJK, heading),
        "only shared Properties heading paints CJK"
    );
    let clip_name = ct_i18n::tr!("timeline-clip-name", name = CJK);
    assert!(
        h.query_by_role_and_label(Role::Button, &clip_name)
            .is_none()
    );
    before.check(app(&mut h));
    glyphs(&h, "visible non-Annotation Properties heading alone");
}

pub(super) fn hidden_editor() {
    let (mut h, id, label) = editor_only();
    let at = h
        .get_by_role_and_label(Role::TextInput, &label)
        .rect()
        .center();
    wheel(&mut h, at, egui::vec2(0.0, -150.0));
    assert!(
        !painted(&h, ASCII, h.ctx.viewport_rect()),
        "fixture: both name surfaces are clipped before introducing CJK"
    );
    set_name(&mut h, id, CJK);
    let before = Snapshot::take(app(&mut h));
    settle(&mut h);
    assert!(
        !painted(&h, CJK, h.ctx.viewport_rect()),
        "fully clipped Group name stays unpainted"
    );
    assert!(
        !missing(&h.ctx).is_empty(),
        "fully clipped Group name editor must not load optional fonts"
    );
    before.check(app(&mut h));
    h.get_by_role_and_label(Role::TextInput, &label)
        .scroll_to_me();
    settle(&mut h);
    let field = h.get_by_role_and_label(Role::TextInput, &label);
    assert_eq!(field.value().as_deref(), Some(CJK));
    assert!(painted(&h, CJK, field.rect()));
    // ScrollIntoView reveals the heading as well in this layout. The preceding
    // clipped negative is isolated; independent typing/Paste cover the editor.
    let heading = h.get_by_role_and_label(Role::Label, CJK).rect();
    assert!(painted(&h, CJK, heading));
    before.check(app(&mut h));
    glyphs(&h, "revealed Group name controls");
}

pub(super) fn labels() {
    for narrow in [false, true] {
        let (mut h, id) = fresh(false);
        app(&mut h)
            .edit("Generated hidden-name geometry", |p| {
                let at = p.timeline.find(id).unwrap();
                let c = &mut p.timeline.tracks[at.track].clips[at.index];
                c.start = Time::ZERO;
                c.duration = Time::from_millis(if narrow { 100 } else { 200_000 });
                Ok(())
            })
            .unwrap();
        app(&mut h).state.timeline.pixels_per_second = 120.0;
        app(&mut h).state.timeline.scroll_seconds = if narrow { 0.0 } else { 100.0 };
        h.run_idle();
        set_name(&mut h, id, CJK);
        let before = Snapshot::take(app(&mut h));
        settle(&mut h);
        let label = ct_i18n::tr!("timeline-clip-name", name = CJK);
        let body = h.get_by_role_and_label(Role::Button, &label).rect();
        assert!(body.is_positive() && h.ctx.viewport_rect().intersects(body));
        if narrow {
            assert!(
                body.width() <= 24.0,
                "fixture: actual narrow name body {body:?}"
            );
        }
        assert!(!painted(&h, CJK, h.ctx.viewport_rect()));
        assert!(
            !missing(&h.ctx).is_empty(),
            "unpainted long/narrow clip name must remain lazy"
        );
        before.check(app(&mut h));
        app(&mut h).state.timeline.pixels_per_second = if narrow { 1200.0 } else { 120.0 };
        app(&mut h).state.timeline.scroll_seconds = if narrow { 0.0 } else { 0.12 };
        settle(&mut h);
        let body = h.get_by_role_and_label(Role::Button, &label).rect();
        assert!(painted(&h, CJK, body));
        before.check(app(&mut h));
        glyphs(&h, "actually revealed non-Annotation clip label");
    }
}
