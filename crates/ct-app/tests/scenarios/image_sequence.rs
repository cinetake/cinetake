use super::*;

pub fn flow() {
    use ct_app::image_sequence_import as import;
    use ct_model::FrameRate;
    use egui::accesskit::Role;
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("Frames Кириллица");
    std::fs::create_dir(&input).unwrap();
    for n in 1..=12 {
        let mut bytes = b"P6\n8 4\n255\n".to_vec();
        bytes.extend([20, 80, n * 15].repeat(32));
        std::fs::write(input.join(format!("shot{n}.ppm")), bytes).unwrap();
    }
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    h.get_by_role_and_label(Role::Button, "Import image sequence")
        .click();
    h.run_idle();
    assert!(app(&mut h).state.image_sequence.is_open());
    assert!(
        h.get_by_label("Create and import video")
            .accesskit_node()
            .is_disabled()
    );
    h.key_press(Key::Escape);
    h.run_idle();
    assert!(!app(&mut h).state.image_sequence.is_open());
    assert!(!app(&mut h).doc.is_dirty());
    app(&mut h).state.run(Action::ImportImageSequence);
    h.run_idle();
    let ctx = h.ctx.clone();
    import::choose_first(&ctx, app(&mut h), input.join("shot1.ppm"));
    h.run_idle();
    assert_eq!(
        app(&mut h)
            .state
            .image_sequence
            .draft
            .as_ref()
            .unwrap()
            .plan
            .as_ref()
            .unwrap()
            .frames
            .len(),
        12
    );
    {
        let draft = app(&mut h).state.image_sequence.draft.as_mut().unwrap();
        draft.name = "Sequence fixture".into();
        draft.output_dir = dir.path().join("assets");
    }
    h.run_steps(3);
    h.run_idle();
    h.get_by_role_and_label(Role::ComboBox, "Sequence frame rate")
        .click();
    h.run_idle();
    h.get_by_label("24").click();
    h.run_idle();
    assert_eq!(
        app(&mut h)
            .state
            .image_sequence
            .draft
            .as_ref()
            .unwrap()
            .frame_rate,
        FrameRate::FPS_24
    );
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_idle();
    assert!(
        app(&mut h).root_project().media.is_empty(),
        "modal blocks document undo"
    );
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_steps(3);
        h.run_idle();
        screenshot(&mut h, &format!("phase10d-sequence-{suffix}"));
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_steps(3);
    h.run_idle();
    h.get_by_label("Create and import video").click();
    h.run_idle();
    assert!(!app(&mut h).state.image_sequence.is_open());
    assert_eq!(app(&mut h).root_project().media.len(), 1);
    let imported = app(&mut h).root_project().media[0].clone();
    assert_eq!(imported.name, "Sequence fixture");
    assert!(imported.path.is_file());
    assert_eq!(imported.info.duration, ct_model::Time::from_seconds(0.5));
    assert_eq!(app(&mut h).root_project().required_version(), 1);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert!(app(&mut h).root_project().media.is_empty());
    assert!(
        !app(&mut h).doc.editor.can_undo(),
        "one import produces one undo step"
    );
    assert!(
        imported.path.is_file(),
        "undo must retain assets needed by redo"
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project().media, [imported]);

    // Cancel a submitted worker before any result can be adopted, including a
    // very fast worker that already queued its completed output.
    import::open(app(&mut h));
    import::choose_first(&ctx, app(&mut h), input.join("shot1.ppm"));
    h.run_idle();
    let cancel_dir = dir.path().join("cancelled");
    app(&mut h)
        .state
        .image_sequence
        .draft
        .as_mut()
        .unwrap()
        .output_dir = cancel_dir.clone();
    import::start(&ctx, app(&mut h));
    app(&mut h).state.image_sequence.cancel();
    h.run_steps(3);
    h.run_idle();
    assert_eq!(app(&mut h).root_project().media.len(), 1);
    let start = std::time::Instant::now();
    while cancel_dir.exists() && std::fs::read_dir(&cancel_dir).unwrap().next().is_some() {
        assert!(
            start.elapsed().as_secs() < 5,
            "cancelled worker did not release staging file"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
