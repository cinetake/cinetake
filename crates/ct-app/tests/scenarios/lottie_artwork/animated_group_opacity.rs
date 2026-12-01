use super::*;

#[test]
fn lottie_animated_group_opacity_import_overlap_colors_reset_history_and_embedded_frames_scenario()
{
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("animated-group-opacity.json");
    let leaf = |x, color| serde_json::json!({"ty":"gr","it":[{"ty":"rc","p":{"a":0,"k":[x,8]},"s":{"a":0,"k":[12,12]},"r":{"a":0,"k":0}},{"ty":"fl","c":color,"o":{"a":0,"k":100}}]});
    let blue = serde_json::json!({"a":1,"k":[{"t":0,"s":[0,0,1],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[0,1,0]}]});
    let mut red = leaf(10, serde_json::json!({"a":0,"k":[1,0,0,1]}));
    red["it"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"ty":"tr","p":{"a":0,"k":[1,0]}}));
    let json=serde_json::json!({"v":"5.12.2","w":32,"h":16,"ip":0,"op":20,"fr":10,"layers":[{"ty":4,"ip":0,"op":20,"ks":{"o":{"a":0,"k":50}},"shapes":[
        {"ty":"gr","it":[leaf(18,blue),red,{"ty":"tr","o":{"a":1,"k":[{"t":0,"s":[0],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[100]}]}}]},
        {"ty":"gr","it":[{"ty":"rc","p":{"a":0,"k":[29,2]},"s":{"a":0,"k":[4,4]},"r":{"a":0,"k":0}},{"ty":"fl","c":{"a":0,"k":[0,1,0,1]}},{"ty":"tr","o":{"a":0,"k":25}}]}
    ]}]}).to_string();
    std::fs::write(&source, &json).unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 960.0));
    settle(&mut h);
    app(&mut h)
        .edit("Generated group-opacity canvas", |project| {
            project.settings.canvas = [32, 16];
            project.settings.background = [0, 0, 0, 255];
            Ok(())
        })
        .unwrap();
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let id = ct_app::lottie_artwork::import_file(app(&mut h), &source).unwrap();
    settle(&mut h);
    let imported = app(&mut h).root_project().clone();
    let original = artwork(&mut h, id);
    assert_eq!(imported.required_version(), 34);
    assert_eq!(original.layers[0].opacity_groups.len(), 2);
    assert!(original.layers[0].opacity_groups[1].opacity_track.is_some());
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
    fn check(
        h: &mut Harness<'static, Option<EditorApp>>,
        at: ct_model::Time,
        red: u8,
        front: [u8; 4],
    ) {
        let undo = app(h).doc.editor.undo_id();
        app(h).set_selection(Vec::new());
        app(h).state.playhead = at;
        settle(h);
        let frame =
            ct_engine::export::render_frame(app(h).root_project(), at, [32, 16], None).unwrap();
        let rect = app(h).state.canvas.last_view;
        let canvas = h.render().unwrap();
        for (x, y, expected) in [
            (6, 8, [red, 0, 0, 255]),
            (14, 8, front),
            (22, 8, front),
            (29, 2, [0, 32, 0, 255]),
        ] {
            let index = (y * 32 + x) * 4;
            assert!(
                frame[index..index + 4]
                    .iter()
                    .zip(expected)
                    .all(|(a, b)| a.abs_diff(b) <= 1),
                "frame{at:?} at{x},{y}: {:?}",
                &frame[index..index + 4]
            );
            let shown = canvas
                .get_pixel(
                    (rect.left() + rect.width() * x as f32 / 32.0) as u32,
                    (rect.top() + rect.height() * y as f32 / 16.0) as u32,
                )
                .0;
            assert!(
                shown
                    .into_iter()
                    .zip(expected)
                    .all(|(a, b)| a.abs_diff(b) <= 2),
                "canvas{at:?} at{x},{y}: {shown:?}"
            );
        }
        assert_eq!(app(h).doc.editor.undo_id(), undo);
    }
    check(&mut h, ct_model::Time::ZERO, 0, [0, 0, 0, 255]);
    check(
        &mut h,
        ct_model::Time::from_millis(500),
        64,
        [0, 32, 32, 255],
    );
    check(
        &mut h,
        ct_model::Time::from_millis(1000),
        128,
        [0, 128, 0, 255],
    );
    assert_eq!(app(&mut h).root_project(), &imported);
    app(&mut h)
        .edit("Generated trimmed double-speed group opacity", |project| {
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
        ct_model::Time::from_millis(50),
        64,
        [0, 32, 32, 255],
    );
    check(
        &mut h,
        ct_model::Time::from_millis(300),
        128,
        [0, 128, 0, 255],
    );
    let timed = app(&mut h).root_project().clone();
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    let label = ct_i18n::tr!("lottie-paint-fill", layer = 1_i64, number = 3_i64);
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
    expected.layers[0].shapes[2]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = Some([200, 0, 255, 255]);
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
        ct_model::Time::from_millis(50),
        64,
        [50, 0, 64, 255],
    );
    check(
        &mut h,
        ct_model::Time::from_millis(300),
        128,
        [100, 0, 128, 255],
    );
    assert_eq!(std::fs::read(&source).unwrap(), json.as_bytes());
    let path = directory.path().join("embedded-group-opacity.ctproj");
    app(&mut h).doc.save_as(&path).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(&path).unwrap()).unwrap()["version"],
        34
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
        ct_model::Time::from_millis(50),
        64,
        [0, 32, 32, 255],
    );
    check(
        &mut h,
        ct_model::Time::from_millis(300),
        128,
        [0, 128, 0, 255],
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
    assert_eq!(reopened.root_project().required_version(), 34);
}
