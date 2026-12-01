use super::*;

pub fn flow() {
    use ct_model::cursor::{CursorRecord, CursorWriter};
    use ct_model::media::stream_title;
    use ct_model::{Clip, ClipSource, Speed, Time};

    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    #[cfg(windows)]
    {
        app(&mut h).state.run(Action::Record);
        h.run_steps(3);
        for (language, suffix) in [
            (Language::English, "en"),
            (Language::German, "de"),
            (Language::Russian, "ru"),
        ] {
            let ctx = h.ctx.clone();
            app(&mut h).set_language(&ctx, Some(language));
            h.run_idle();
            screenshot(&mut h, &format!("phase10d-recording-marker-setup-{suffix}"));
        }
        h.key_press(Key::Escape);
        h.run_idle();
        assert!(app(&mut h).state.recorder_dialog.is_none());
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(Language::English));
        h.run_idle();
    }
    let screen = generate_fixture(
        "marker-recording.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=640x360:r=10:d=3",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000:duration=3",
            "-map",
            "0:v",
            "-map",
            "1:a",
            "-map",
            "1:a",
            "-c:v",
            "ffv1",
            "-c:a",
            "pcm_s16le",
            "-metadata:s:v:0",
            &format!("title={}", stream_title::SCREEN),
            "-metadata:s:a:0",
            &format!("title={}", stream_title::MICROPHONE),
            "-metadata:s:a:1",
            &format!("title={}", stream_title::SYSTEM_AUDIO),
        ],
    );
    let camera = generate_fixture(
        "marker-camera.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=blue:s=320x180:r=10:d=3",
            "-c:v",
            "ffv1",
        ],
    );
    // An explicit path different from the normal neighboring filename is preserved.
    let sidecar = screen.with_file_name(format!(
        "marker-recording-explicit.{}",
        ct_brand::CURSOR_EXT
    ));
    let mut writer = CursorWriter::new(std::fs::File::create(&sidecar).unwrap(), 640, 360).unwrap();
    for (at, label) in [
        (0.4, "Opening α"),
        (1.2, "Действие Б"),
        (5.0, "After interrupted video"),
    ] {
        writer
            .write(&CursorRecord::Marker {
                t: Time::from_seconds(at),
                label: label.into(),
            })
            .unwrap();
    }
    writer.flush().unwrap();
    drop(writer);
    let original = std::fs::read(&sidecar).unwrap();
    app(&mut h).edit("Existing content", |project| {
        project.timeline.insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Color([30, 40, 50, 255]),
                Time::ZERO,
                None,
            ),
        )?;
        project.timeline.set_magnetic(0, true)
    });
    app(&mut h).import_recording_with_webcam(screen, sidecar.clone(), Some(camera));
    run_until(&mut h, |app| {
        app.state.quick_layout.is_some() && !app.media.is_busy()
    });
    h.run_steps(2);
    keep_recording_layout(&mut h);
    let placed = app(&mut h).root_project().clone();
    let ids = app(&mut h).state.selection.clone();
    assert_eq!(ids.len(), 4, "screen, microphone, system audio and camera");
    let screen = ids[0];
    assert_eq!(placed.timeline.clip(screen).unwrap().markers.len(), 3);
    for id in &ids[1..] {
        assert!(
            placed.timeline.clip(*id).unwrap().markers.is_empty(),
            "sound/camera parts do not duplicate chapter points"
        );
    }
    let times = |project: &ct_model::Project| {
        project
            .timeline
            .resolved_markers()
            .iter()
            .map(|marker| marker.time)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        times(&placed),
        vec![Time::from_seconds(2.4), Time::from_seconds(3.2)]
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project().timeline.all_clip_ids().len(),
        1,
        "placement including markers is one undo"
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    assert_eq!(app(&mut h).root_project(), &placed);
    app(&mut h).edit("Speed recording", |project| {
        project
            .timeline
            .set_speed(&[screen], Speed::from_ppm(2_000_000), None)
    });
    h.run_idle();
    assert_eq!(
        times(app(&mut h).root_project()),
        vec![Time::from_seconds(2.2), Time::from_seconds(2.6)]
    );
    app(&mut h)
        .edit("Group recording", |project| {
            project.timeline.group_clips(&ids)
        })
        .unwrap();
    h.run_idle();
    assert_eq!(
        times(app(&mut h).root_project()),
        vec![Time::from_seconds(2.2), Time::from_seconds(2.6)]
    );
    app(&mut h).state.run(Action::ManageMarkers);
    h.run_idle();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("phase10d-recording-markers-{suffix}"));
    }
    assert_eq!(
        std::fs::read(&sidecar).unwrap(),
        original,
        "editing never rewrites the recorded log"
    );
}
