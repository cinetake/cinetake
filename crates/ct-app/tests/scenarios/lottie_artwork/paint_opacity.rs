use super::*;

#[test]
fn lottie_animated_paint_opacity_import_colors_reset_history_and_embedded_frames_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("animated-paint-opacity.json");
    let json=serde_json::json!({"v":"5.12.2","fr":10,"ip":0,"op":20,"w":32,"h":24,"assets":[],"layers":[{
        "ty":4,"ip":0,"op":20,"ks":{},"shapes":[
            {"ty":"rc","p":{"a":0,"k":[16,12]},"s":{"a":0,"k":[16,16]},"r":{"a":0,"k":0}},
            {"ty":"st","c":{"a":0,"k":[0,0,1,1]},"w":{"a":0,"k":4},"o":{"a":1,"k":[{"t":0,"s":[100],"h":1},{"t":10,"s":[50]}]}},
            {"ty":"fl","c":{"a":1,"k":[{"t":0,"s":[1,0,0],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[0,1,0]}]},"o":{"a":1,"k":[{"t":0,"s":[0],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[100]}]}}
        ]
    }]}).to_string();
    std::fs::write(&source, &json).unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 960.0));
    settle(&mut h);
    app(&mut h)
        .edit("Generated opacity canvas", |project| {
            project.settings.canvas = [32, 24];
            project.settings.background = [0, 0, 0, 255];
            Ok(())
        })
        .unwrap();
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let id = ct_app::lottie_artwork::import_file(app(&mut h), &source).unwrap();
    settle(&mut h);
    let imported = app(&mut h).root_project().clone();
    let original = artwork(&mut h, id);
    assert_eq!(original.layers[0].paint_opacity_tracks.len(), 2);
    assert_eq!(imported.required_version(), 32);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
    fn check(
        h: &mut Harness<'static, Option<EditorApp>>,
        at: ct_model::Time,
        fill: [u8; 4],
        stroke: [u8; 4],
    ) {
        let history = app(h).doc.editor.undo_id();
        app(h).set_selection(Vec::new());
        app(h).state.playhead = at;
        settle(h);
        let frame =
            ct_engine::export::render_frame(app(h).root_project(), at, [32, 24], None).unwrap();
        let rect = app(h).state.canvas.last_view;
        let canvas = h.render().unwrap();
        for (x, expected) in [(16, fill), (7, stroke)] {
            let offset = (12 * 32 + x) * 4;
            assert!(
                frame[offset..offset + 4]
                    .iter()
                    .zip(expected)
                    .all(|(a, b)| a.abs_diff(b) <= 1),
                "frame at{at:?},x{x}: {:?}",
                &frame[offset..offset + 4]
            );
            let shown = canvas
                .get_pixel(
                    (rect.left() + rect.width() * x as f32 / 32.0) as u32,
                    (rect.top() + rect.height() * 0.5) as u32,
                )
                .0;
            assert!(
                shown
                    .into_iter()
                    .zip(expected)
                    .all(|(a, b)| a.abs_diff(b) <= 2),
                "canvas at{at:?},x{x}: {shown:?}"
            );
        }
        assert_eq!(app(h).doc.editor.undo_id(), history);
    }
    check(
        &mut h,
        ct_model::Time::ZERO,
        [0, 0, 0, 255],
        [0, 0, 255, 255],
    );
    check(
        &mut h,
        ct_model::Time::from_millis(500),
        [64, 64, 0, 255],
        [0, 0, 255, 255],
    );
    check(
        &mut h,
        ct_model::Time::from_millis(1000),
        [0, 255, 0, 255],
        [0, 0, 128, 255],
    );
    assert_eq!(app(&mut h).root_project(), &imported);
    // Ordinary saved trim/speed fields; pointer route below edits the real paint.
    app(&mut h)
        .edit("Generated trimmed double-speed opacity", |project| {
            let at = project.timeline.find(id).unwrap();
            let clip = &mut project.timeline.tracks[at.track].clips[at.index];
            clip.source_in = ct_model::Time::from_millis(400);
            clip.duration = ct_model::Time::from_millis(600);
            clip.speed = ct_model::Speed::from_factor(2.0);
            Ok(())
        })
        .unwrap();
    check(
        &mut h,
        ct_model::Time::from_millis(100),
        [61, 92, 0, 255],
        [0, 0, 255, 255],
    );
    check(
        &mut h,
        ct_model::Time::from_millis(300),
        [0, 255, 0, 255],
        [0, 0, 128, 255],
    );
    let timed = app(&mut h).root_project().clone();
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    let label = ct_i18n::tr!("lottie-paint-fill", layer = 1_i64, number = 1_i64);
    h.get_by_role_and_label(Role::ColorWell, &label)
        .scroll_to_me();
    settle(&mut h);
    h.get_by_role_and_label(Role::ColorWell, &label).click();
    settle(&mut h);
    h.query_all_by_role(Role::SpinButton)
        .find(|node| {
            node.accesskit_node()
                .value()
                .is_some_and(|value| value.starts_with("R "))
        })
        .expect("red channel in real paint popup")
        .click();
    settle(&mut h);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text("200".into()));
    h.key_press(egui::Key::Enter);
    settle(&mut h);
    h.key_press(egui::Key::Escape);
    settle(&mut h);
    app(&mut h).finish_live_edit();
    let mut expected = original.clone();
    expected.layers[0].shapes[0]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = Some([200, 0, 0, 255]);
    assert_eq!(artwork(&mut h, id), expected);
    let edited = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &timed);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    check(
        &mut h,
        ct_model::Time::from_millis(100),
        [120, 0, 0, 255],
        [0, 0, 255, 255],
    );
    check(
        &mut h,
        ct_model::Time::from_millis(300),
        [200, 0, 0, 255],
        [0, 0, 128, 255],
    );
    assert_eq!(std::fs::read(&source).unwrap(), json.as_bytes());
    let path = directory.path().join("embedded-paint-opacity.ctproj");
    app(&mut h).doc.save_as(&path).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(&path).unwrap()).unwrap()["version"],
        32
    );
    std::fs::remove_file(&source).unwrap();
    app(&mut h).doc = ct_app::document::Document::open(&path).unwrap();
    assert_eq!(app(&mut h).root_project(), &edited);
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    let reset = format!("{}: {}", ct_i18n::tr("svg-reset-color"), label);
    h.get_by_role_and_label(Role::Button, &reset).scroll_to_me();
    settle(&mut h);
    h.get_by_role_and_label(Role::Button, &reset).click();
    settle(&mut h);
    assert_eq!(artwork(&mut h, id), original);
    check(
        &mut h,
        ct_model::Time::from_millis(100),
        [61, 92, 0, 255],
        [0, 0, 255, 255],
    );
    check(
        &mut h,
        ct_model::Time::from_millis(300),
        [0, 255, 0, 255],
        [0, 0, 128, 255],
    );
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(artwork(&mut h, id), original);
    app(&mut h).doc.save_as(&path).unwrap();
    let reopened = ct_app::document::Document::open(&path).unwrap();
    assert_eq!(reopened.root_project(), app(&mut h).root_project());
    assert_eq!(reopened.root_project().required_version(), 32);
}
