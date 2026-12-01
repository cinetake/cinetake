//! The ordinary effect review remains usable when its picture is matte-wrapped.
use super::*;
use ct_model::matte::{Matte, MatteMode, MatteSource};

#[test]
fn custom_color_track_matte_preview_apply_pixels_and_one_undo() {
    let _guard = crate::UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let owned = crate::failure_artifacts::FailureArtifacts::new("ct-custom-color-matte-");
    let receiver_path = owned.path().join("receiver.png");
    let matte_path = owned.path().join("half-alpha.png");
    let package_path = owned.path().join("invert.ctfx");
    image::RgbaImage::from_pixel(160, 90, image::Rgba([230, 40, 60, 255]))
        .save(&receiver_path)
        .unwrap();
    image::RgbaImage::from_fn(160, 90, |x, _| {
        image::Rgba(if x < 80 { [255; 4] } else { [0; 4] })
    })
    .save(&matte_path)
    .unwrap();
    std::fs::write(
        &package_path,
        br#"{"version":1,"profile":"clip-color-v1","name":"Invert mix","author":"Generated test fixture","license":"CC0-1.0","expression":"mix(rgb, vec3f(1.0) - rgb, vec3f(p.x))","parameters":[{"id":"strength","label":"Strength","min":0,"default":1,"max":1}],"required_capabilities":["clip-color"]}"#,
    )
    .unwrap();

    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 900.0));
    h.run_idle();
    app(&mut h)
        .edit("Generated matte canvas", |project| {
            project.settings.canvas = [160, 90];
            project.settings.background = [11, 17, 23, 255];
            while project.timeline.tracks.len() < 2 {
                project.timeline.add_track(project.timeline.tracks.len());
            }
            Ok(())
        })
        .unwrap();
    app(&mut h).import_files(vec![receiver_path.clone(), matte_path.clone()]);
    run_until(&mut h, |app| app.project().media.len() == 2);
    let receiver_media = app(&mut h)
        .project()
        .media
        .iter()
        .find(|item| item.path.file_name() == receiver_path.file_name())
        .unwrap()
        .id;
    let matte_media = app(&mut h)
        .project()
        .media
        .iter()
        .find(|item| item.path.file_name() == matte_path.file_name())
        .unwrap()
        .id;
    let receiver = app(&mut h)
        .add_media_to_timeline(receiver_media, 0, Time::ZERO)
        .unwrap();
    let mask = app(&mut h)
        .add_media_to_timeline(matte_media, 1, Time::ZERO)
        .unwrap();
    app(&mut h)
        .edit("Generated hidden alpha matte", |project| {
            let source = project.timeline.tracks[1].id;
            project.timeline.tracks[1].hidden = true;
            project.timeline.tracks[1].name = Some("Generated alpha mask".into());
            let at = project.timeline.find(receiver).unwrap();
            project.timeline.tracks[at.track].clips[at.index]
                .effects
                .matte = Some(Matte {
                source: MatteSource::Track(source),
                mode: MatteMode::Alpha,
            });
            Ok(())
        })
        .unwrap();
    app(&mut h).set_selection(vec![receiver]);
    let time = Time::from_seconds(1.0);
    app(&mut h).state.playhead = time;
    run_until(&mut h, |app| {
        app.player.position() == time
            && app.player.frame(receiver).is_some()
            && app.player.frame(mask).is_some()
            && app.player.frames_ready()
    });
    assert!(!app(&mut h).player.is_playing());
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();

    click(&mut h, Role::Button, "custom-color-title");
    ct_app::custom_color::submit_package(app(&mut h), &package_path);
    h.run_idle();
    click(&mut h, Role::Button, "custom-color-preview");
    assert!(
        !h.get_by_role_and_label(Role::Button, &ct_i18n::tr("prefs-apply"))
            .accesskit_node()
            .is_disabled(),
        "a visible matte-wrapped receiver must allow applying the previewed effect"
    );
    let preview = h
        .get_by_role_and_label(Role::Image, &ct_i18n::tr("custom-color-preview"))
        .rect();
    let capture = h.render().unwrap();
    let samples = [(40, 45), (120, 45)];
    let expected = [[25, 215, 195, 255], [11, 17, 23, 255]];
    let actual: Vec<_> = samples
        .iter()
        .map(|&(x, y)| {
            let point = preview.min
                + egui::vec2(
                    preview.width() * x as f32 / 160.0,
                    preview.height() * y as f32 / 90.0,
                );
            capture.get_pixel(point.x as u32, point.y as u32).0
        })
        .collect();
    assert_eq!(actual.as_slice(), &expected);
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);

    click(&mut h, Role::Button, "prefs-apply");
    let applied = app(&mut h).root_project().clone();
    let mut expected_project = before.clone();
    let at = expected_project.timeline.find(receiver).unwrap();
    expected_project.timeline.tracks[at.track].clips[at.index]
        .effects
        .custom_color = applied
        .timeline
        .clip(receiver)
        .unwrap()
        .effects
        .custom_color
        .clone();
    assert!(
        applied
            .timeline
            .clip(receiver)
            .unwrap()
            .effects
            .custom_color
            .is_some()
    );
    assert_eq!(
        applied, expected_project,
        "only the selected effect slot changes"
    );
    let frame = ct_engine::export::render_frame(&applied, time, [160, 90], None).unwrap();
    for (index, &(x, y)) in samples.iter().enumerate() {
        let offset = (y * 160 + x) as usize * 4;
        assert_eq!(&frame[offset..offset + 4], &actual[index]);
    }
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &applied);
    ct_i18n::set_language(Language::English);
}
