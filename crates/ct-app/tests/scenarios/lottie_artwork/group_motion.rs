use super::*;

#[test]
fn lottie_direct_group_motion_import_preview_colors_reset_history_and_embedded_frames_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("direct-group-motion.json");
    let rectangle = |position, size, color| {
        serde_json::json!({"ty":"gr","it":[
            {"ty":"rc","p":{"a":0,"k":position},"s":{"a":0,"k":size},"r":{"a":0,"k":0}},
            {"ty":"fl","c":{"a":0,"k":color},"o":{"a":0,"k":100}}
        ]})
    };
    let mut local = rectangle([2, 1], [4, 2], [1, 0, 0, 1]);
    local["it"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"ty":"tr","p":{"a":0,"k":[4,2]}}));
    let json=serde_json::json!({"v":"5.12.2","w":48,"h":32,"ip":0,"op":20,"fr":10,"layers":[{
        "ty":4,"ip":0,"op":20,"ks":{"p":{"a":0,"k":[3,4]}},"shapes":[
            {"ty":"gr","it":[local,{"ty":"tr","a":{"a":0,"k":[1,1]},"p":{"a":1,"k":[{"t":0,"s":[18,4],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[20,5]}]},"s":{"a":1,"k":[{"t":0,"s":[100,100],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[200,100]}]},"r":{"a":1,"k":[{"t":0,"s":[0],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[90]}]},"o":{"a":0,"k":100}}]},
            rectangle([4,3],[4,2],[0,1,0,1])
        ]
    }]}).to_string();
    std::fs::write(&source, &json).unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 960.0));
    settle(&mut h);
    app(&mut h)
        .edit("Generated group motion canvas", |project| {
            project.settings.canvas = [48, 32];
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
    assert_eq!(imported.required_version(), 33);
    assert_eq!(original.layers[0].transform_groups.len(), 1);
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
        x: usize,
        y: usize,
        red: u8,
    ) {
        let undo = app(h).doc.editor.undo_id();
        app(h).set_selection(Vec::new());
        app(h).state.playhead = at;
        settle(h);
        let frame =
            ct_engine::export::render_frame(app(h).root_project(), at, [48, 32], None).unwrap();
        let rect = app(h).state.canvas.last_view;
        let canvas = h.render().unwrap();
        for (x, y, expected) in [
            (x, y, [red, 0, 0, 255]),
            (7, 7, [0, 255, 0, 255]),
            (21, 7, [0, 0, 0, 255]),
        ] {
            let offset = (y * 48 + x) * 4;
            assert!(
                frame[offset..offset + 4]
                    .iter()
                    .zip(expected)
                    .all(|(a, b)| a.abs_diff(b) <= 1),
                "frame{at:?} at{x},{y}: {:?}",
                &frame[offset..offset + 4]
            );
            let shown = canvas
                .get_pixel(
                    (rect.left() + rect.width() * x as f32 / 48.0) as u32,
                    (rect.top() + rect.height() * y as f32 / 32.0) as u32,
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
    check(&mut h, ct_model::Time::ZERO, 25, 10, 255);
    check(&mut h, ct_model::Time::from_millis(500), 25, 14, 255);
    check(&mut h, ct_model::Time::from_millis(1000), 21, 17, 255);
    assert_eq!(app(&mut h).root_project(), &imported);
    app(&mut h)
        .edit("Generated trimmed double-speed group motion", |project| {
            let at = project.timeline.find(id).unwrap();
            let clip = &mut project.timeline.tracks[at.track].clips[at.index];
            clip.source_in = ct_model::Time::from_millis(400);
            clip.duration = ct_model::Time::from_millis(600);
            clip.speed = ct_model::Speed::from_factor(2.0);
            Ok(())
        })
        .unwrap();
    check(&mut h, ct_model::Time::from_millis(50), 25, 14, 255);
    check(&mut h, ct_model::Time::from_millis(300), 21, 17, 255);
    let timed = app(&mut h).root_project().clone();
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    let label = ct_i18n::tr!("lottie-paint-fill", layer = 1_i64, number = 2_i64);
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
    expected.layers[0].shapes[1]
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
    check(&mut h, ct_model::Time::from_millis(50), 25, 14, 200);
    check(&mut h, ct_model::Time::from_millis(300), 21, 17, 200);
    assert_eq!(std::fs::read(&source).unwrap(), json.as_bytes());
    let path = directory.path().join("embedded-group-motion.ctproj");
    app(&mut h).doc.save_as(&path).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(&path).unwrap()).unwrap()["version"],
        33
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
    check(&mut h, ct_model::Time::from_millis(50), 25, 14, 255);
    check(&mut h, ct_model::Time::from_millis(300), 21, 17, 255);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(artwork(&mut h, id), original);
    app(&mut h).doc.save_as(&path).unwrap();
    let reopened = ct_app::document::Document::open(&path).unwrap();
    assert_eq!(reopened.root_project(), app(&mut h).root_project());
    assert_eq!(reopened.root_project().required_version(), 33);
    let saved_bytes = std::fs::read(&path).unwrap();
    let good = app(&mut h).root_project().clone();
    app(&mut h)
        .edit("Generated later unrepresentable group sample", |project| {
            let at = project.timeline.find(id).unwrap();
            let ClipSource::Lottie(artwork) =
                &mut project.timeline.tracks[at.track].clips[at.index].source
            else {
                panic!()
            };
            let artwork = std::sync::Arc::make_mut(artwork);
            artwork.layers[0].shapes[1].transform = [1_000_000.0, 0.0, 0.0, 1.0, 4.0, 2.0];
            let transform = &mut artwork.layers[0].transform_groups[0].transform;
            transform.anchor = [0.0, 0.0];
            transform.position = ct_model::lottie::LottieTrack::Static([0.0, 0.0]);
            transform.rotation = ct_model::lottie::LottieTrack::Static(0.0);
            transform.scale = ct_model::lottie::LottieTrack::Keyframes(vec![
                ct_model::lottie::LottieKey {
                    frame: 0.0,
                    value: [100.0, 100.0],
                    easing: ct_model::lottie::LottieEase::Hold,
                },
                ct_model::lottie::LottieKey {
                    frame: 10.0,
                    value: [100.0001, 100.0],
                    easing: ct_model::lottie::LottieEase::Hold,
                },
            ]);
            Ok(())
        })
        .unwrap();
    let failing = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    app(&mut h).state.playhead = ct_model::Time::from_millis(300);
    settle(&mut h);
    let message = ct_i18n::tr("lottie-group-sample-unavailable");
    assert!(
        h.query_by_label(&message).is_some(),
        "real canvas exposes the sample refusal"
    );
    assert_eq!(
        app(&mut h)
            .scene_cache
            .lottie_sample_error()
            .unwrap()
            .source_frame,
        10
    );
    assert!(matches!(
        ct_engine::export::render_frame(
            app(&mut h).root_project(),
            ct_model::Time::from_millis(300),
            [48, 32],
            None
        ),
        Err(ct_engine::export::ExportError::LottieSample(_))
    ));
    let rect = app(&mut h).state.canvas.last_view;
    let error_picture = h.render().unwrap();
    let covered = error_picture
        .get_pixel(
            (rect.left() + rect.width() * 7.0 / 48.0) as u32,
            (rect.top() + rect.height() * 7.0 / 32.0) as u32,
        )
        .0;
    assert_eq!(
        covered,
        [0, 0, 0, 255],
        "failed preview does not show a partial green sibling"
    );
    assert_eq!(app(&mut h).root_project(), &failing);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    app(&mut h).state.playhead = ct_model::Time::ZERO;
    settle(&mut h);
    assert!(
        h.query_by_label(&message).is_none(),
        "next valid source sample clears the notice"
    );
    assert!(app(&mut h).scene_cache.lottie_sample_error().is_none());
    assert!(
        ct_engine::export::render_frame(
            app(&mut h).root_project(),
            ct_model::Time::ZERO,
            [48, 32],
            None
        )
        .is_ok()
    );
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    app(&mut h).set_selection(vec![id]);
    app(&mut h).state.canvas.snap_guides = false;
    settle(&mut h);
    let before_drag = app(&mut h).root_project().clone();
    let rect = app(&mut h).state.canvas.last_view;
    let start = egui::pos2(
        rect.left() + rect.width() * 10.0 / 48.0,
        rect.top() + rect.height() * 7.0 / 32.0,
    );
    h.event(egui::Event::PointerMoved(start));
    h.event(egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(1);
    let end = start + egui::vec2(45.0, 10.0);
    h.event(egui::Event::PointerMoved(end));
    h.run_steps(2);
    assert!(
        app(&mut h).state.canvas.drag.is_some(),
        "real normal-stage gesture owns the held pointer"
    );
    assert_ne!(
        app(&mut h).root_project(),
        &before_drag,
        "real held drag changes the clip"
    );
    let held = app(&mut h).root_project().clone();
    let held_history = app(&mut h).doc.editor.undo_id();
    app(&mut h).state.playhead = ct_model::Time::from_millis(300);
    h.run_steps(2);
    assert!(h.query_by_label(&message).is_some());
    assert!(
        app(&mut h).state.canvas.drag.is_some(),
        "render failure retains the owned gesture"
    );
    let released = end + egui::vec2(50.0, 0.0);
    h.event(egui::Event::PointerMoved(released));
    h.run_steps(2);
    assert_eq!(
        app(&mut h).root_project(),
        &held,
        "error surface suppresses further drag updates"
    );
    assert_eq!(
        app(&mut h).doc.editor.undo_id(),
        held_history,
        "error appearance does not commit history"
    );
    h.event(egui::Event::PointerButton {
        pos: released,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    settle(&mut h);
    assert!(
        app(&mut h).state.canvas.drag.is_none(),
        "explicit release retires owned gesture"
    );
    assert_eq!(app(&mut h).root_project(), &held);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(
        app(&mut h).root_project(),
        &before_drag,
        "one Undo restores the real complete drag"
    );
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &good);
    assert_eq!(std::fs::read(&path).unwrap(), saved_bytes);
}
