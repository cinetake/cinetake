use super::*;

pub fn flow() {
    use ct_app::ui::quick_layout;
    use ct_model::effects::MaskShape;
    let screen = generate_fixture(
        "quick-screen.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=1280x720:r=10:d=2",
            "-c:v",
            "ffv1",
        ],
    );
    let camera = generate_fixture(
        "quick-camera.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "smptebars=s=640x480:r=10:d=2",
            "-c:v",
            "ffv1",
        ],
    );
    let cursor = screen.with_extension(ct_brand::CURSOR_EXT);
    std::fs::write(&cursor, "").unwrap();
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).import_recording_with_webcam(screen.clone(), cursor.clone(), Some(camera.clone()));
    run_until(&mut h, |a| {
        a.state.quick_layout.is_some() && a.player.frames_ready()
    });
    // The asynchronously opened modal needs its measured size before centering.
    h.run_steps(2);
    h.run_idle();
    let before = app(&mut h).project().clone();
    let previous_undo = app(&mut h).doc.editor.undo_id();
    h.get_by_label("Portrait 9:16").click();
    h.run_idle();
    h.get_by_label("Soft frame").click();
    h.run_idle();
    h.get_by_label("Circle").click();
    h.run_idle();
    assert_eq!(
        app(&mut h).project(),
        &before,
        "trying layouts changes only the draft"
    );
    assert_eq!(app(&mut h).doc.editor.undo_id(), previous_undo);
    let ctx = h.ctx.clone();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        app(&mut h).set_language(&ctx, Some(language));
        h.run_steps(3);
        h.run_idle();
        screenshot(&mut h, &format!("phase10c-quick-layout-{suffix}"));
    }
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
    h.get_by_label("Apply layout").click();
    h.run_idle();
    assert!(app(&mut h).state.quick_layout.is_none());
    assert_eq!(app(&mut h).project().settings.canvas, [1080, 1920]);
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clips_recursive()
            .iter()
            .any(|clip| clip
                .effects
                .mask
                .is_some_and(|mask| mask.shape == MaskShape::Ellipse))
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), previous_undo);
    let screen_id = app(&mut h).state.selection[0];
    let camera_id = app(&mut h).state.selection[1];
    quick_layout::open(app(&mut h), screen_id, Some(camera_id));
    h.run_idle();
    h.get_by_label("Square 1:1").click();
    h.run_idle();
    h.get_by_label("Keep recording layout").click();
    h.run_idle();
    assert_eq!(
        app(&mut h).project(),
        &before,
        "skipping preserves the recording exactly"
    );
    assert_eq!(app(&mut h).doc.editor.undo_id(), previous_undo);
    // Native close must expose the save question above the draft layout.
    quick_layout::open(app(&mut h), screen_id, Some(camera_id));
    h.run_idle();
    h.input_mut()
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .events
        .push(egui::ViewportEvent::Close);
    h.run_steps(3);
    assert!(app(&mut h).state.quick_layout.is_none());
    assert!(matches!(
        app(&mut h).state.pending,
        Some(ct_app::app::Pending::Quit)
    ));
    h.get_by_label("Cancel").click();
    h.run_idle();
    assert!(app(&mut h).state.pending.is_none());
    assert_eq!(app(&mut h).project(), &before);

    // Imports finishing together must each receive a separate layout step.
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).import_recording_with_webcam(screen, cursor.clone(), None);
    app(&mut h).import_recording_with_webcam(camera, cursor, None);
    run_until(&mut h, |a| {
        a.state.quick_layout.is_some() && !a.media.is_busy()
    });
    h.run_steps(2);
    h.run_idle();
    assert_eq!(app(&mut h).project().timeline.clips_recursive().len(), 1);
    h.get_by_label("Keep recording layout").click();
    h.run_idle();
    assert!(app(&mut h).state.quick_layout.is_some());
    assert_eq!(app(&mut h).project().timeline.clips_recursive().len(), 2);
    h.get_by_label("Keep recording layout").click();
    h.run_idle();
    assert!(app(&mut h).state.quick_layout.is_none());
}
