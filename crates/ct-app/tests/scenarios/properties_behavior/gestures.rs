use super::*;

pub(super) fn typing() {
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let (mut h, id) = fresh(language, true);
        let before = app(&mut h).project().clone();
        let undo = app(&mut h).doc.editor.undo_id();
        let label = tr("group-name");
        h.get_by_role_and_label(Role::TextInput, &label).click();
        h.step();
        for name in ["Inspector first", "Inspector final Ω"] {
            replace_text(&mut h, name);
            assert_eq!(clip(&mut h, id).name.as_deref(), Some(name));
            assert_eq!(
                app(&mut h).doc.editor.undo_id(),
                undo,
                "typing remains one open gesture"
            );
            h.step(); // Heading is drawn before the editor: inspect the next pass.
            h.get_by_role_and_label(Role::Label, name);
            assert_eq!(
                h.get_by_role_and_label(Role::TextInput, &label)
                    .value()
                    .as_deref(),
                Some(name)
            );
            assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
        }
        app(&mut h).finish_live_edit();
        let changed = app(&mut h).project().clone();
        let mut expected = before.clone();
        model_clip(&mut expected, id).name = Some("Inspector final Ω".into());
        assert_eq!(changed, expected);
        history(&mut h, Action::Undo, &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
        h.get_by_role_and_label(Role::Label, "Inspector original");
        history(&mut h, Action::Redo, &changed);
        h.get_by_role_and_label(Role::Label, "Inspector final Ω");
        h.remove_cursor();
        h.run_idle();
        screenshot(&mut h, &format!("phase13-properties-live-{suffix}"));
    }
}

pub(super) fn pointer() {
    let (mut h, id) = fresh(Language::English, false);
    let before = app(&mut h).project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let start = x_rect(&h).center();
    h.hover_at(start);
    h.step();
    pointer_event(&mut h, start, true);
    let mut previous = 0.0;
    for delta in [18.0, 42.0] {
        h.hover_at(start + egui::vec2(delta, 0.0));
        h.step();
        let current = clip(&mut h, id).transform.position.value[0];
        assert!(
            current > previous,
            "each held pointer move changes the live position"
        );
        previous = current;
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
        h.step();
        assert_eq!(
            shown_x(&h),
            f64::from(current),
            "next pass shows held live position"
        );
        assert!(app(&mut h).is_dragging_edit());
    }
    pointer_event(&mut h, start + egui::vec2(42.0, 0.0), false);
    h.remove_cursor();
    h.run_idle();
    let changed = app(&mut h).project().clone();
    let mut expected = before.clone();
    model_clip(&mut expected, id).transform.position.value[0] = previous;
    assert_eq!(changed, expected, "pointer gesture changes only X");
    history(&mut h, Action::Undo, &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    assert_eq!(shown_x(&h), 0.0);
    history(&mut h, Action::Redo, &changed);
    assert_eq!(shown_x(&h), f64::from(previous));
}
