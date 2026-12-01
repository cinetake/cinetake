use super::*;

pub fn flow() {
    use ct_app::ui::{groups, markers};
    use ct_model::{Clip, ClipSource, Time};
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    let id = app(&mut h)
        .edit("Marker fixture", |p| {
            p.timeline.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(6.0),
                    ClipSource::Color([35, 85, 140, 255]),
                    Time::ZERO,
                    None,
                ),
            )
        })
        .unwrap();
    app(&mut h).state.selection = vec![id];
    app(&mut h).state.playhead = Time::from_seconds(2.0);
    app(&mut h).state.run(Action::AddClipMarker);
    h.run_idle();
    let added = app(&mut h).root_project().clone();
    assert_eq!(added.timeline.clip(id).unwrap().markers.len(), 1);
    let field = h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Marker label");
    field.focus();
    field.type_text("Chapter source α");
    h.run_idle();
    h.key_press(Key::Escape);
    h.run_idle();
    assert!(!app(&mut h).state.markers.open);
    let named = app(&mut h).root_project().clone();
    assert_eq!(
        named.timeline.clip(id).unwrap().markers[0].label,
        "Chapter source α"
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &added,
        "typing marker label is one undo"
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    let from = h
        .get_by_label("Clip marker: Chapter source α")
        .rect()
        .center();
    let distance = app(&mut h).state.timeline.pixels_per_second;
    drag_between(&mut h, from, from + egui::vec2(distance, 0.0));
    h.run_idle();
    assert_eq!(
        app(&mut h).project().timeline.clip(id).unwrap().markers[0].source_time,
        Time::from_seconds(3.0)
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &named, "flag drag is one undo");
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    let group = app(&mut h)
        .edit("Group marker fixture", |p| p.timeline.group_clips(&[id]))
        .unwrap();
    groups::open(app(&mut h), group);
    h.run_idle();
    let before = app(&mut h).root_project().clone();
    app(&mut h).state.playhead = Time::from_seconds(1.0);
    app(&mut h).state.run(Action::AddMarker);
    h.run_idle();
    let marker = app(&mut h).project().timeline.markers[0].id;
    markers::open_timeline(app(&mut h), marker);
    h.run_idle();
    let field = h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Marker label");
    field.focus();
    field.type_text("Nested timeline Б");
    h.run_idle();
    h.key_press(Key::Escape);
    h.run_idle();
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &before,
        "child edits use global history"
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    groups::navigate(app(&mut h), Vec::new());
    h.run_idle();
    assert_eq!(app(&mut h).project().timeline.resolved_markers().len(), 2);
    app(&mut h).state.run(Action::ManageMarkers);
    h.run_idle();
    let resolved = app(&mut h).project().timeline.resolved_markers();
    app(&mut h).state.markers.selected = Some(resolved[1].address.clone());
    h.run_idle();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("phase10d-markers-{suffix}"));
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
    let before = app(&mut h).root_project().clone();
    h.get_by_role_and_label(egui::accesskit::Role::Button, &ct_i18n::tr("marker-remove"))
        .click();
    h.run_idle();
    assert_eq!(app(&mut h).project().timeline.resolved_markers().len(), 1);
    h.key_press(Key::Escape);
    h.run_idle();
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &before,
        "nested marker delete is one undo"
    );
    locked_nested_ruler(&mut h, group);
}

fn locked_nested_ruler(h: &mut Harness<'static, Option<EditorApp>>, group: ct_model::ClipId) {
    app(h).edit("Lock marker group", |p| {
        let at = p.timeline.find(group).unwrap();
        p.timeline.tracks[at.track].locked = true;
        Ok(())
    });
    ct_app::ui::groups::open(app(h), group);
    h.run_idle();
    assert!(app(h).is_focused_scope_locked());
    let before = app(h).root_project().clone();
    let undo = app(h).doc.editor.undo_id();
    let label = "Timeline marker: Nested timeline Б";
    let from = h
        .get_by_role_and_label(egui::accesskit::Role::Button, label)
        .rect()
        .center();
    let distance = app(h).state.timeline.pixels_per_second;
    drag_between(h, from, from + egui::vec2(distance, 0.0));
    h.run_idle();
    assert_eq!(
        app(h).root_project(),
        &before,
        "a focused ruler drag respects the ancestor lock"
    );
    let flag = h
        .get_by_role_and_label(egui::accesskit::Role::Button, label)
        .rect()
        .center();
    click_pointer(h, flag, egui::PointerButton::Secondary);
    h.run_idle();
    let remove_label = format!(
        "{}  {}",
        egui_phosphor::regular::TRASH,
        ct_i18n::tr("marker-remove")
    );
    let remove = h.get_by_role_and_label(egui::accesskit::Role::Button, &remove_label);
    assert!(remove.accesskit_node().is_disabled());
    let point = remove.rect().center();
    click_pointer(h, point, egui::PointerButton::Primary);
    h.key_press(Key::Escape);
    h.run_idle();
    assert_eq!(
        app(h).root_project(),
        &before,
        "a locked ruler marker cannot be removed"
    );
    assert_eq!(
        app(h).doc.editor.undo_id(),
        undo,
        "blocked ruler actions create no undo step"
    );
}

fn click_pointer(
    h: &mut Harness<'static, Option<EditorApp>>,
    pos: egui::Pos2,
    button: egui::PointerButton,
) {
    h.hover_at(pos);
    h.step();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
}
