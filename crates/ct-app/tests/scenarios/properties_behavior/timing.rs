use super::*;

pub(super) fn run() {
    let (mut h, id) = fresh(Language::English, true);
    let before = app(&mut h).project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let speed = tr("prop-speed");
    h.get_by_role_and_label(Role::SpinButton, &speed).click();
    h.step();
    replace_text(&mut h, "2");
    assert_eq!(
        (clip(&mut h, id).speed, clip(&mut h, id).duration),
        (Speed::from_factor(2.0), secs(3))
    );
    assert_eq!(
        number(&h, "speed-fit"),
        3.0,
        "later Fit field refreshes in the same speed-edit pass"
    );
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    h.step();
    replace_text(&mut h, "1");
    assert_eq!(
        app(&mut h).project(),
        &before,
        "returning speed to the start restores exact source timing"
    );
    assert_eq!(number(&h, "speed-fit"), 6.0);
    h.key_press(Key::Enter);
    h.run_idle();
    assert_eq!(
        app(&mut h).doc.editor.undo_id(),
        undo,
        "return-to-start creates no undo step"
    );

    // Actual discrete speed change still refreshes Fit, then Undo/Redo refreshes it.
    set_number(&mut h, "prop-speed", 2.0);
    assert_eq!(number(&h, "speed-fit"), 3.0);
    h.run_idle();
    let changed = app(&mut h).project().clone();
    history(&mut h, Action::Undo, &before);
    assert_eq!(number(&h, "speed-fit"), 6.0);
    history(&mut h, Action::Redo, &changed);
    assert_eq!(number(&h, "speed-fit"), 3.0);
    history(&mut h, Action::Undo, &before);

    app(&mut h)
        .edit("Generated still", |p| {
            let c = model_clip(p, id);
            c.speed = Speed::STILL;
            c.duration = secs(2);
            c.source_in = secs(3);
            Ok(())
        })
        .unwrap();
    h.run_idle();
    let frozen = app(&mut h).project().clone();
    let frozen_undo = app(&mut h).doc.editor.undo_id();
    set_number(&mut h, "prop-duration", 3.0);
    assert_eq!(clip(&mut h, id).duration, secs(3));
    assert_eq!(
        h.get_by_role_and_label(Role::Button, "3 s")
            .accesskit_node()
            .toggled(),
        Some(egui::accesskit::Toggled::True),
        "later freeze chip reflects the same-pass new length"
    );
    h.run_idle();
    let extended = app(&mut h).project().clone();
    let mut expected = frozen.clone();
    model_clip(&mut expected, id).duration = secs(3);
    assert_eq!(extended, expected);
    history(&mut h, Action::Undo, &frozen);
    assert_eq!(app(&mut h).doc.editor.undo_id(), frozen_undo);
    assert_eq!(number(&h, "prop-duration"), 2.0);
    history(&mut h, Action::Redo, &extended);
    assert_eq!(number(&h, "prop-duration"), 3.0);
    assert_eq!(clip(&mut h, id).source_in, secs(3));
}
