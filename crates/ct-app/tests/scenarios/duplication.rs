use super::*;

pub fn flow() {
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    let id = app(&mut h)
        .add_annotation(
            ct_model::Annotation::text("Duplicate me"),
            Some(0),
            ct_model::Time::ZERO,
        )
        .unwrap();
    let clipboard = app(&mut h).project().timeline.copy_clips(&[id]);
    app(&mut h).state.clipboard = Some(clipboard.clone());
    let before = app(&mut h).project().clone();
    let previous_undo = app(&mut h).doc.editor.undo_id();
    h.run_idle();
    h.key_press_modifiers(Modifiers::COMMAND, Key::D);
    h.run_idle();
    assert_eq!(app(&mut h).project().timeline.all_clip_ids().len(), 2);
    assert_eq!(app(&mut h).state.clipboard, Some(clipboard));
    assert_ne!(app(&mut h).state.selection, vec![id]);
    let copies = app(&mut h).state.selection.clone();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_steps(3);
        h.run_idle();
        h.get_by_label(&ct_i18n::tr("menu-edit")).click();
        h.run_steps(2);
        h.get_by_label_contains(&Action::Duplicate.label());
        assert!(egui::Popup::is_any_open(&h.ctx), "Edit menu is open");
        screenshot(&mut h, &format!("phase10d-duplicate-{suffix}"));
        h.key_press(Key::Escape);
        h.run_idle();
        assert!(!egui::Popup::is_any_open(&h.ctx), "Escape closes the menu");
        assert_eq!(
            app(&mut h).state.selection,
            copies,
            "closing the menu retains the duplicated clips' selection"
        );
    }
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), previous_undo);
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
}
