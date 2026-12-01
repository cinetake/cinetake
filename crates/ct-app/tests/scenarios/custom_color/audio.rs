//! Generated local-track audio remains visible in the real effect review.
use super::*;
use ct_model::annotation::AudioVisualizerSource;
use ct_model::{Animatable, Annotation, Clip, ClipSource};
use std::io::Write;

fn write_stereo(path: &std::path::Path) {
    let rate = 48_000u32;
    let bytes = rate * 4;
    let mut file = std::fs::File::create_new(path).unwrap();
    file.write_all(b"RIFF").unwrap();
    file.write_all(&(36 + bytes).to_le_bytes()).unwrap();
    file.write_all(b"WAVEfmt ").unwrap();
    file.write_all(&16u32.to_le_bytes()).unwrap();
    file.write_all(&1u16.to_le_bytes()).unwrap();
    file.write_all(&2u16.to_le_bytes()).unwrap();
    file.write_all(&rate.to_le_bytes()).unwrap();
    file.write_all(&(rate * 4).to_le_bytes()).unwrap();
    file.write_all(&4u16.to_le_bytes()).unwrap();
    file.write_all(&16u16.to_le_bytes()).unwrap();
    file.write_all(b"data").unwrap();
    file.write_all(&bytes.to_le_bytes()).unwrap();
    for sample in 0..rate {
        for (frequency, amplitude) in [(1000.0, 0.25), (750.0, 0.0625)] {
            let value =
                (std::f64::consts::TAU * frequency * sample as f64 / rate as f64).sin() * amplitude;
            file.write_all(&((value * 32768.0).round() as i16).to_le_bytes())
                .unwrap();
        }
    }
    file.sync_all().unwrap();
}

#[test]
fn custom_color_preview_keeps_local_audio_bars_and_reports_unbound_source() {
    let _guard = crate::UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let owned = crate::failure_artifacts::FailureArtifacts::new("ct-custom-color-audio-");
    let image_path = owned.path().join("receiver.png");
    let audio_path = owned.path().join("stereo.wav");
    let package_path = owned.path().join("invert.ctfx");
    image::RgbaImage::from_pixel(160, 90, image::Rgba([230, 40, 60, 255]))
        .save(&image_path)
        .unwrap();
    write_stereo(&audio_path);
    std::fs::write(
        &package_path,
        br#"{"version":1,"profile":"clip-color-v1","name":"Invert mix","author":"Generated test fixture","license":"CC0-1.0","expression":"mix(rgb, vec3f(1.0) - rgb, vec3f(p.x))","parameters":[{"id":"strength","label":"Strength","min":0,"default":1,"max":1}],"required_capabilities":["clip-color"]}"#,
    )
    .unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 900.0));
    h.run_idle();
    app(&mut h)
        .edit("Generated visualizer canvas", |project| {
            project.settings.canvas = [320, 180];
            project.settings.background = [11, 17, 23, 255];
            while project.timeline.tracks.len() < 3 {
                project.timeline.add_track(project.timeline.tracks.len());
            }
            Ok(())
        })
        .unwrap();
    app(&mut h).import_files(vec![image_path.clone(), audio_path.clone()]);
    run_until(&mut h, |app| app.project().media.len() == 2);
    let image = app(&mut h)
        .project()
        .media
        .iter()
        .find(|item| item.path.file_name() == image_path.file_name())
        .unwrap()
        .id;
    let audio = app(&mut h)
        .project()
        .media
        .iter()
        .find(|item| item.path.file_name() == audio_path.file_name())
        .unwrap()
        .id;
    app(&mut h)
        .add_media_to_timeline(audio, 0, Time::ZERO)
        .unwrap();
    let receiver = app(&mut h)
        .add_media_to_timeline(image, 1, Time::ZERO)
        .unwrap();
    let bars = app(&mut h)
        .edit("Generated local bars", |project| {
            let mut annotation = Annotation::audio_level_bars();
            annotation.size = [80.0, 120.0];
            annotation.style.fill = Some([20, 240, 90, 255]);
            annotation.audio_source =
                AudioVisualizerSource::TrackPreMaster(project.timeline.tracks[0].id);
            let mut clip = Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            );
            clip.transform.position = Animatable::constant([100.0, 0.0]);
            project.timeline.insert_clip(2, clip)
        })
        .unwrap();
    app(&mut h).set_selection(vec![receiver]);
    let time = Time::from_seconds(0.5);
    app(&mut h).state.playhead = time;
    run_until(&mut h, |app| {
        app.player.position() == time && app.player.frame(receiver).is_some()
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
            .is_disabled()
    );
    // The shared analysis updates the real paused preview. Probe rendered
    // pixels instead of requesting the legacy composition-only analyzer.
    let probes = [(120, 90), (238, 64), (282, 100), (282, 64)];
    let expected = [
        [25, 215, 195, 255],
        [20, 240, 90, 255],
        [20, 240, 90, 255],
        [11, 17, 23, 255],
    ];
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        h.run_steps(1);
        let preview = h
            .get_by_role_and_label(Role::Image, &ct_i18n::tr("custom-color-preview"))
            .rect();
        let capture = h.render().unwrap();
        let actual = probes.map(|(x, y)| {
            let point = preview.min
                + egui::vec2(
                    preview.width() * x as f32 / 320.0,
                    preview.height() * y as f32 / 180.0,
                );
            capture.get_pixel(point.x as u32, point.y as u32).0
        });
        if actual == expected {
            break;
        }
        if std::time::Instant::now() >= deadline {
            assert_eq!(
                actual, expected,
                "preview must retain both effect and audio visualizer pixels"
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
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
    assert_eq!(applied, expected_project);
    let frame = ct_engine::export::render_frame(&applied, time, [320, 180], None).unwrap();
    for (index, &(x, y)) in probes.iter().enumerate() {
        let offset = (y * 320 + x) as usize * 4;
        assert_eq!(&frame[offset..offset + 4], &expected[index]);
    }
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &applied);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();

    // An unavailable visualizer must report its own status without preventing
    // a valid color effect from being previewed and applied.
    app(&mut h)
        .edit("Unbound local visualizer control", |project| {
            let at = project.timeline.find(bars).unwrap();
            let ClipSource::Annotation(annotation) =
                &mut project.timeline.tracks[at.track].clips[at.index].source
            else {
                unreachable!()
            };
            annotation.audio_source = AudioVisualizerSource::Unbound;
            Ok(())
        })
        .unwrap();
    app(&mut h).set_selection(vec![receiver]);
    h.run_idle();
    let unavailable_before = app(&mut h).root_project().clone();
    let unavailable_history = app(&mut h).doc.editor.undo_id();
    click(&mut h, Role::Button, "custom-color-title");
    ct_app::custom_color::submit_package(app(&mut h), &package_path);
    h.run_idle();
    click(&mut h, Role::Button, "custom-color-preview");
    assert!(
        !h.get_by_role_and_label(Role::Button, &ct_i18n::tr("prefs-apply"))
            .accesskit_node()
            .is_disabled()
    );
    assert!(
        h.query_all_by_label(&ct_i18n::tr("audio-source-unavailable"))
            .next()
            .is_some()
    );
    assert!(
        h.query_all_by_label(&ct_i18n::tr("custom-color-pause"))
            .next()
            .is_none()
    );
    assert_eq!(app(&mut h).root_project(), &unavailable_before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), unavailable_history);
    click(&mut h, Role::Button, "prefs-apply");
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(receiver)
            .unwrap()
            .effects
            .custom_color
            .is_some()
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &unavailable_before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), unavailable_history);
    ct_i18n::set_language(Language::English);
}
