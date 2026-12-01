use super::*;

pub fn flow() {
    use ct_model::{Clip, ClipSource, Speed, Time};
    let path = generate_fixture(
        "filmstrip-colors.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=red:s=160x90:r=10:d=1",
            "-f",
            "lavfi",
            "-i",
            "color=green:s=160x90:r=10:d=1",
            "-f",
            "lavfi",
            "-i",
            "color=blue:s=160x90:r=10:d=1",
            "-filter_complex",
            "[0:v][1:v][2:v]concat=n=3:v=1:a=0",
            "-c:v",
            "ffv1",
        ],
    );
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).import_files(vec![path]);
    run_until(&mut h, |a| {
        !a.media.is_busy() && !a.project().media.is_empty()
    });
    let media = app(&mut h).project().media[0].id;
    let clip = app(&mut h)
        .edit("Filmstrip fixture", |p| {
            p.timeline.insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(3.0),
                    ClipSource::Media {
                        media,
                        video_stream: Some(0),
                        audio_stream: None,
                    },
                    Time::ZERO,
                    Some(Time::from_seconds(3.0)),
                ),
            )
        })
        .unwrap();
    app(&mut h).state.timeline.pixels_per_second = 180.0;
    h.run_steps(3);
    run_until(&mut h, |a| !a.filmstrips.is_busy());
    assert_colors(&mut h, &[(0.4, 0), (1.5, 1), (2.6, 2)]);
    let original = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_idle();
        screenshot(&mut h, &format!("phase10d-filmstrips-{suffix}"));
    }
    app(&mut h).state.timeline.scroll_seconds = 0.3;
    h.run_steps(3);
    run_until(&mut h, |a| !a.filmstrips.is_busy());
    assert_colors(&mut h, &[(0.4, 0), (1.5, 1), (2.6, 2)]);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    assert_eq!(app(&mut h).root_project(), &original);
    app(&mut h).state.timeline.scroll_seconds = 0.0;
    app(&mut h).edit("Freeze filmstrip", |p| {
        let at = p.timeline.find(clip).unwrap();
        let c = &mut p.timeline.tracks[at.track].clips[at.index];
        c.source_in = Time::from_seconds(2.5);
        c.speed = Speed::STILL;
        Ok(())
    });
    h.run_steps(3);
    run_until(&mut h, |a| !a.filmstrips.is_busy());
    assert_colors(&mut h, &[(0.4, 2), (1.5, 2), (2.6, 2)]);
    app(&mut h).state.run(Action::Undo);
    h.run_steps(3);
    run_until(&mut h, |a| !a.filmstrips.is_busy());
    assert_colors(&mut h, &[(0.4, 0), (1.5, 1), (2.6, 2)]);
    assert_eq!(app(&mut h).root_project(), &original);
}

fn assert_colors(h: &mut Harness<'static, Option<EditorApp>>, samples: &[(f64, usize)]) {
    let points: Vec<_> = samples
        .iter()
        .map(|(time, _)| {
            let a = app(h);
            a.state.timeline.screen_pos(
                ct_model::Time::from_seconds(*time),
                0,
                a.project().timeline.tracks.len(),
            ) + egui::vec2(0.0, 7.0)
        })
        .collect();
    let image = h
        .render()
        .expect("filmstrip pixel reference requires the available GPU adapter");
    for ((time, dominant), point) in samples.iter().zip(points) {
        let pixel = image
            .get_pixel(point.x.round() as u32, point.y.round() as u32)
            .0;
        assert!(
            pixel[*dominant] > 90 && (0..3).filter(|i| i != dominant).all(|i| pixel[i] < 70),
            "filmstrip at {time}: {pixel:?}"
        );
    }
}
