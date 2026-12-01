//! Real horizontal tab reveal and localized name/history/navigation workflows.
use super::*;

pub(super) fn hidden_tab() {
    let (mut h, id) = fresh(true);
    let source = app(&mut h)
        .project()
        .timeline
        .clip(id)
        .unwrap()
        .source
        .clone();
    let fillers = app(&mut h)
        .edit("Generated tab geometry", |p| {
            let mut ids = Vec::new();
            for index in 0..8 {
                let mut c = Clip::new(
                    Time::from_millis(200_000 + index * 10_000),
                    Time::from_millis(6000),
                    source.clone(),
                    Time::ZERO,
                    Some(Time::from_millis(6000)),
                );
                c.name = Some(format!("Generated wide ASCII navigation filler {index:02}"));
                ids.push(p.timeline.insert_clip(0, c)?);
            }
            Ok(ids)
        })
        .unwrap();
    // Setup uses actual public navigation with ASCII names; only the final UI is
    // painted. This creates normal tabs/LocalViews, never private injected state.
    for group in fillers.into_iter().chain([id]) {
        ct_app::ui::groups::open(app(&mut h), group);
        ct_app::ui::groups::navigate(app(&mut h), vec![]);
    }
    app(&mut h).state.selection.clear();
    app(&mut h).state.timeline.pixels_per_second = 120.0;
    app(&mut h).state.timeline.scroll_seconds = 0.0;
    h.run_idle();
    let label = ct_i18n::tr!("group-tab", name = ASCII);
    let tab = h.get_by_role_and_label(Role::Button, &label).rect();
    assert!(
        tab.left() >= h.ctx.viewport_rect().right(),
        "fixture: final ASCII tab must be wholly to the right: {tab:?}"
    );
    assert!(!painted(&h, ASCII, h.ctx.viewport_rect()));
    assert!(!missing(&h.ctx).is_empty());
    set_name(&mut h, id, CJK);
    let before = Snapshot::take(app(&mut h));
    settle(&mut h);
    let label = ct_i18n::tr!("group-tab", name = CJK);
    let tab = h.get_by_role_and_label(Role::Button, &label).rect();
    assert!(tab.left() >= h.ctx.viewport_rect().right());
    assert!(
        app(&mut h).doc.editor.path().is_empty(),
        "no active group breadcrumb alternative"
    );
    assert!(!painted(&h, CJK, h.ctx.viewport_rect()));
    assert!(
        !missing(&h.ctx).is_empty(),
        "fully clipped Group tab must not load optional fonts"
    );
    before.check(app(&mut h));
    h.get_by_role_and_label(Role::Button, &label).scroll_to_me();
    settle(&mut h);
    let tab = h.get_by_role_and_label(Role::Button, &label);
    assert!(
        painted(&h, CJK, tab.rect()),
        "real horizontal scroll reveals the tab text"
    );
    assert_eq!(
        tab.accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::False)
    );
    before.check(app(&mut h));
    glyphs(&h, "actual revealed inactive Group tab");
}

pub(super) fn localized() {
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let (mut h, id) = fresh(true);
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        app(&mut h).state.selection = vec![id];
        app(&mut h).settings.show_properties = true;
        h.run_idle();
        assert!(
            !missing(&h.ctx).is_empty(),
            "localized ASCII UI remains unprimed"
        );
        let before = app(&mut h).root_project().clone();
        let undo = app(&mut h).doc.editor.undo_id();
        let name = format!("{CJK} · Ω {suffix}");
        let field = ct_i18n::tr("group-name");
        let input = h.get_by_role_and_label(Role::TextInput, &field);
        assert!(painted(&h, ASCII, input.rect()));
        input.click();
        h.step();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.event(egui::Event::Paste(name.clone()));
        h.step();
        settle(&mut h);
        let mut expected = before.clone();
        let at = expected.timeline.find(id).unwrap();
        expected.timeline.tracks[at.track].clips[at.index].name = Some(name.clone());
        assert_eq!(app(&mut h).root_project(), &expected);
        assert_eq!(
            app(&mut h).doc.editor.undo_id(),
            undo,
            "rename remains a single open gesture"
        );
        let input = h.get_by_role_and_label(Role::TextInput, &field);
        assert_eq!(input.value().as_deref(), Some(name.as_str()));
        assert!(painted(&h, &name, input.rect()));
        assert!(missing(&h.ctx).is_empty());
        assert_eq!(app(&mut h).settings.effective_language(), language);
        assert_eq!(ct_i18n::language(), language);

        // The actual Open button finishes typing and changes focus, without
        // introducing a second model edit/history step.
        let open = Action::OpenGroup.label();
        h.get_by_role_and_label(Role::Button, &open).click();
        h.run_idle();
        assert_eq!(app(&mut h).doc.editor.path(), &[id]);
        assert_eq!(app(&mut h).root_project(), &expected);
        let renamed_undo = app(&mut h).doc.editor.undo_id();
        assert_ne!(renamed_undo, undo);
        app(&mut h).state.playhead = Time::from_millis(200);
        app(&mut h).player.seek(Time::from_millis(200));
        h.run_idle();
        let breadcrumb = h.get_by_role_and_label(Role::Button, &name);
        assert!(painted(&h, &name, breadcrumb.rect()));
        let main = ct_i18n::tr("group-main-timeline");
        h.get_by_role_and_label(Role::Button, &main).click();
        h.run_idle();
        assert!(app(&mut h).doc.editor.path().is_empty());
        assert_eq!(app(&mut h).state.playhead, Time::ZERO);
        let tab = ct_i18n::tr!("group-tab", name = name.clone());
        h.get_by_role_and_label(Role::Button, &tab).click();
        h.run_idle();
        assert_eq!(app(&mut h).doc.editor.path(), &[id]);
        assert_eq!(app(&mut h).state.playhead, Time::from_millis(200));
        assert_eq!(app(&mut h).root_project(), &expected);
        assert_eq!(app(&mut h).doc.editor.undo_id(), renamed_undo);
        app(&mut h).state.run(Action::Undo);
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &before);
        assert_eq!(
            app(&mut h).doc.editor.undo_id(),
            undo,
            "one rename is one root Undo"
        );
        app(&mut h).state.run(Action::Redo);
        h.run_idle();
        assert_eq!(app(&mut h).root_project(), &expected);
        assert_eq!(app(&mut h).doc.editor.path(), &[id]);
        let snapshot = Snapshot::take(app(&mut h));
        h.remove_cursor();
        settle(&mut h);
        snapshot.check(app(&mut h));
        let breadcrumb = h.get_by_role_and_label(Role::Button, &name);
        assert!(painted(&h, &name, breadcrumb.rect()));
        screenshot(&mut h, &format!("phase13-group-name-navigation-{suffix}"));
    }
}
