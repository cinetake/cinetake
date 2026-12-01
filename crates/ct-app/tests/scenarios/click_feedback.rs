use super::*;

pub fn flow() {
    use ct_app::ui::tools::Tool;
    use ct_model::{
        Time,
        cursor::{CursorRecord, CursorWriter, MouseButton},
        cursor_effects::ClickStyle,
    };
    let recording = generate_fixture(
        "block1-click-feedback.mkv",
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=0x153048:s=640x360:r=10:d=2",
            "-c:v",
            "ffv1",
            "-metadata:s:v:0",
            "title=Screen",
        ],
    );
    let sidecar = recording.with_extension(ct_brand::CURSOR_EXT);
    let mut writer = CursorWriter::new(std::fs::File::create(&sidecar).unwrap(), 640, 360).unwrap();
    writer
        .write(&CursorRecord::Move {
            t: Time::ZERO,
            x: 320.0,
            y: 180.0,
            image: 0,
            visible: true,
        })
        .unwrap();
    for (at, button) in [(0.5, MouseButton::Left), (0.9, MouseButton::Right)] {
        writer
            .write(&CursorRecord::Click {
                t: Time::from_seconds(at),
                x: 320.0,
                y: 180.0,
                button,
                down: true,
            })
            .unwrap();
    }
    writer.flush().unwrap();
    drop(writer);
    let mut h = harness(Language::English, ThemeChoice::Dark);
    h.run_idle();
    app(&mut h).import_files(vec![recording.clone()]);
    run_until(&mut h, |a| {
        !a.media.is_busy() && !a.project().media.is_empty()
    });
    let media = app(&mut h).project().media[0].id;
    let id = app(&mut h)
        .add_media_to_timeline(media, 0, Time::ZERO)
        .unwrap();
    app(&mut h).state.selection = vec![id];
    app(&mut h).state.active_tool = Tool::Cursor;
    app(&mut h).settings.show_tools = true;
    app(&mut h).settings.show_properties = false;
    h.run_idle();
    h.get_by_label("Click target").scroll_to_me();
    h.run_idle();
    h.get_by_label("Click target").click();
    h.run_idle();
    assert_eq!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .cursor
            .clicks
            .unwrap()
            .style,
        ClickStyle::Target
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .cursor
            .clicks
            .is_none()
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    h.get_by_label("Click sound").scroll_to_me();
    h.run_idle();
    h.get_by_label("Click sound").click();
    h.run_idle();
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .cursor
            .click_sound
            .is_some()
    );
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert!(
        app(&mut h)
            .project()
            .timeline
            .clip(id)
            .unwrap()
            .cursor
            .click_sound
            .is_none()
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    app(&mut h).settings.show_properties = true;
    app(&mut h).state.playhead = Time::from_millis(550);
    app(&mut h).player.seek(Time::from_millis(550));
    h.run_idle();
    h.get_by_label("Click sound volume").scroll_to_me();
    h.run_idle();
    let before = app(&mut h).root_project().clone();
    let from = h.get_by_label("Click sound volume").rect().center();
    drag_between(&mut h, from, from + egui::vec2(22.0, 0.0));
    h.run_idle();
    assert_ne!(app(&mut h).root_project(), &before);
    app(&mut h).state.run(Action::Undo);
    h.run_idle();
    assert_eq!(
        app(&mut h).root_project(),
        &before,
        "one volume gesture is one undo step"
    );
    app(&mut h).state.run(Action::Redo);
    h.run_idle();
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let ctx = h.ctx.clone();
        app(&mut h).set_language(&ctx, Some(language));
        h.run_steps(3);
        h.run_idle();
        run_until(&mut h, |a| {
            a.player.frames_ready() && !a.player.is_settling()
        });
        let a = app(&mut h);
        assert_eq!(a.shown_time(), Time::from_millis(550));
        assert_eq!(a.player.frame_time(id), Some(Time::from_millis(500)));
        let clip = a.project().timeline.clip(id).unwrap();
        let track = ct_model::cursor::CursorTrack::load(&sidecar).unwrap();
        let active: Vec<_> = track
            .active_clicks(
                ct_engine::composition::source_time(a.project(), clip, a.shown_time()),
                clip.cursor.clicks.unwrap().duration,
            )
            .collect();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].0.button, MouseButton::Left);
        let scale = a.state.canvas.last_view.width() / a.canvas_size()[0] as f32;
        let scene = ct_engine::composition::build_scene(
            a.project(),
            a.shown_time(),
            scale,
            &mut ct_engine::scene_cache::SceneCache::new(),
            |id| a.player.frame(id),
        );
        assert_eq!(
            scene.layers.len(),
            2,
            "decoded picture and target are ready"
        );
        let ct_render::LayerContent::PremultipliedImage(target) = &scene.layers[1].content else {
            panic!("target artwork expected");
        };
        assert!(target.width as f32 <= scene.layers[1].transform.a * scale);
        screenshot(&mut h, &format!("block1-click-feedback-{suffix}"));
    }
    drop(h);
    std::fs::remove_file(recording).unwrap();
    std::fs::remove_file(sidecar).unwrap();
}
