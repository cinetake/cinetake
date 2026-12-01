use super::*;

pub fn flow() {
    let video = generate_fixture(
        "phase10d-browser-video.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=160x90:r=10:d=1",
            "-c:v",
            "ffv1",
        ],
    );
    let audio = generate_fixture(
        "phase10d-browser-audio.wav",
        &[
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=2",
            "-c:a",
            "pcm_s16le",
        ],
    );
    let picture = generate_fixture(
        "phase10d-browser-picture.png",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=80x80",
            "-frames:v",
            "1",
            "-update",
            "1",
        ],
    );
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).import_files(vec![video.clone(), audio.clone(), picture.clone()]);
    run_until(&mut h, |a| {
        a.project().media.len() == 3 && !a.media.is_busy()
    });
    h.run_idle();
    let video_id = app(&mut h)
        .project()
        .media
        .iter()
        .find(|m| m.path == video)
        .unwrap()
        .id;
    app(&mut h)
        .add_media_to_timeline(video_id, 0, ct_model::Time::ZERO)
        .unwrap();
    h.run_idle();
    let role = egui::accesskit::Role::ComboBox;
    h.get_by_role_and_label(role, "Filter media").click();
    h.run_idle();
    h.get_by_label("Images").click();
    h.run_idle();
    assert_eq!(
        app(&mut h).state.media_browser.filter,
        ct_app::media_browser::Filter::Images
    );
    h.get_by_label("phase10d-browser-picture.png");
    assert!(h.query_by_label("phase10d-browser-audio.wav").is_none());
    h.get_by_role_and_label(role, "Sort media").click();
    h.run_idle();
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Duration")
        .click();
    h.run_idle();
    assert_eq!(
        app(&mut h).state.media_browser.sort,
        ct_app::media_browser::Sort::Duration
    );
    h.get_by_label("Reverse order").click();
    h.run_idle();
    assert!(app(&mut h).state.media_browser.reverse);
    h.get_by_label("Search media").focus();
    h.step();
    h.get_by_label("Search media").type_text("no-such-media");
    h.run_idle();
    h.get_by_label("No media matches this search and filter.");
    h.get_by_label("Search media").focus();
    h.step();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.key_press(Key::Backspace);
    h.run_idle();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_steps(3);
        screenshot(&mut h, &format!("phase10d-media-browser-{suffix}"));
    }
    let ctx = h.ctx.clone();
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
    let unused = app(&mut h)
        .project()
        .media
        .iter()
        .find(|m| m.path == picture)
        .unwrap()
        .id;
    app(&mut h).open_preview(&ctx, unused);
    app(&mut h).state.selected_media = Some(unused);
    let before = app(&mut h).root_project().clone();
    let previous_undo = app(&mut h).doc.editor.undo_id();
    app(&mut h).state.run(Action::RemoveUnusedMedia);
    h.run_idle();
    assert_eq!(app(&mut h).root_project().media.len(), 1);
    assert!(app(&mut h).preview.is_none());
    assert!(app(&mut h).state.selected_media.is_none());
    assert!(video.is_file() && audio.is_file() && picture.is_file());
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), previous_undo);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    app(&mut h).import_files(vec![picture.clone()]);
    run_until(&mut h, |a| {
        a.root_project().media.len() == 2 && !a.media.is_busy()
    });
    assert!(
        app(&mut h)
            .root_project()
            .media
            .iter()
            .any(|m| m.path == picture)
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project().media.len(), 1);
}
