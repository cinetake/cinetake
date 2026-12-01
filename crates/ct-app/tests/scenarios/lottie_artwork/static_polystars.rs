//! Generated unrounded Bodymovin polygon/star import with existing edit controls.
use super::*;
use ct_model::Time;

#[test]
fn lottie_static_polystars_import_paint_reset_undo_reopen_and_frame_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("unrounded-polystars.json");
    let value = serde_json::json!({"v":"5.12.2","fr":10,"ip":0,"op":20,"w":80,"h":40,"layers":[{
        "ty":4,"ip":0,"op":20,"ks":{"p":{"a":1,"k":[{"t":0,"s":[0,0],"h":1},{"t":10,"s":[4,0]}]}},"shapes":[
            {"ty":"gr","it":[{"ty":"sr","sy":1,"d":1,"pt":{"a":0,"k":4},"p":{"a":0,"k":[20,20]},"r":{"a":0,"k":0},"or":{"a":0,"k":14},"ir":{"a":0,"k":6},"os":{"a":0,"k":0},"is":{"a":0,"k":0}},{"ty":"fl","c":{"a":0,"k":[0,0,1]},"o":{"a":0,"k":100}}]},
            {"ty":"gr","it":[{"ty":"sr","sy":2,"d":3,"pt":{"a":0,"k":3},"p":{"a":0,"k":[56,20]},"r":{"a":0,"k":90},"or":{"a":0,"k":12},"os":{"a":0,"k":0}},{"ty":"fl","c":{"a":0,"k":[1,0,0]},"o":{"a":0,"k":100}}]}
        ]
    }]});
    let bytes = serde_json::to_vec(&value).unwrap();
    std::fs::write(&source, &bytes).unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 960.0));
    settle(&mut h);
    app(&mut h)
        .edit("Generated unrounded polystar canvas", |project| {
            project.settings.canvas = [80, 40];
            project.settings.background = [0, 0, 0, 255];
            Ok(())
        })
        .unwrap();
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let id = ct_app::lottie_artwork::import_file(app(&mut h), &source).unwrap();
    settle(&mut h);
    assert_eq!(app(&mut h).state.selection, vec![id]);
    assert!(app(&mut h).root_project().media.is_empty());
    let original = artwork(&mut h, id);
    assert_eq!(original.layers[0].shapes.len(), 2);
    assert_eq!(original.layers[0].shapes[0].path.len(), 4);
    assert_eq!(original.layers[0].shapes[1].path.len(), 9);
    assert!(
        original.layers[0]
            .shapes
            .iter()
            .flat_map(|shape| &shape.path)
            .all(|command| matches!(
                command,
                ct_model::svg::SvgCommand::Move(_)
                    | ct_model::svg::SvgCommand::Line(_)
                    | ct_model::svg::SvgCommand::Close
            ))
    );
    let imported = app(&mut h).root_project().clone();
    assert_eq!(imported.required_version(), 22);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);

    fn check(h: &mut Harness<'static, Option<EditorApp>>, at: Time, shift: usize, red: u8) {
        let history = app(h).doc.editor.undo_id();
        app(h).set_selection(Vec::new());
        app(h).state.playhead = at;
        settle(h);
        let frame =
            ct_engine::export::render_frame(app(h).root_project(), at, [80, 40], None).unwrap();
        let rect = app(h).state.canvas.last_view;
        let canvas = h.render().unwrap();
        // The star's arm is blue but its upper corner remains outside. The
        // reversed triangle's positive 90-degree rotation points right.
        for (x, y, color) in [
            (20, 20, [0, 0, 255, 255]),
            (20, 9, [0, 0, 255, 255]),
            (30, 20, [0, 0, 255, 255]),
            (9, 9, [0, 0, 0, 255]),
            (29, 12, [0, 0, 0, 255]),
            (56, 20, [red, 0, 0, 255]),
            (65, 20, [red, 0, 0, 255]),
            (52, 26, [red, 0, 0, 255]),
            (66, 10, [0, 0, 0, 255]),
            (48, 20, [0, 0, 0, 255]),
        ] {
            let x = x + shift;
            let offset = (y * 80 + x) * 4;
            assert_eq!(
                &frame[offset..offset + 4],
                &color,
                "frame {at:?}, ({x},{y})"
            );
            let shown = canvas
                .get_pixel(
                    (rect.left() + rect.width() * (x as f32 + 0.5) / 80.0) as u32,
                    (rect.top() + rect.height() * (y as f32 + 0.5) / 40.0) as u32,
                )
                .0;
            assert!(
                shown
                    .into_iter()
                    .zip(color)
                    .all(|(a, b)| a.abs_diff(b) <= 2),
                "canvas {at:?}, ({x},{y}): {shown:?}"
            );
        }
        assert_eq!(app(h).doc.editor.undo_id(), history);
    }
    check(&mut h, Time::ZERO, 0, 255);
    check(&mut h, Time::from_millis(1000), 4, 255);
    app(&mut h)
        .edit("Generated 2x trimmed polystars", |project| {
            let at = project.timeline.find(id).unwrap();
            let clip = &mut project.timeline.tracks[at.track].clips[at.index];
            clip.source_in = Time::from_millis(400);
            clip.duration = Time::from_millis(600);
            clip.speed = ct_model::Speed::from_ppm(2_000_000);
            Ok(())
        })
        .unwrap();
    let trimmed = app(&mut h).root_project().clone();
    check(&mut h, Time::from_millis(100), 0, 255);
    check(&mut h, Time::from_millis(300), 4, 255);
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
        .expect("real polygon fill red channel")
        .click();
    settle(&mut h);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text("128".into()));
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
        .override_color = Some([128, 0, 0, 255]);
    assert_eq!(artwork(&mut h, id), expected);
    let edited = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &trimmed);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    check(&mut h, Time::from_millis(300), 4, 128);
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
    let saved = directory.path().join("embedded-polystars.ctproj");
    app(&mut h).doc.save_as(&saved).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(&saved).unwrap()).unwrap()["version"],
        22
    );
    std::fs::remove_file(&source).unwrap();
    app(&mut h).doc = ct_app::document::Document::open(&saved).unwrap();
    assert_eq!(app(&mut h).root_project(), &edited);
    check(&mut h, Time::from_millis(300), 4, 128);
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    let reset = format!("{}: {}", ct_i18n::tr("svg-reset-color"), label);
    h.get_by_role_and_label(Role::Button, &reset).scroll_to_me();
    settle(&mut h);
    h.get_by_role_and_label(Role::Button, &reset).click();
    settle(&mut h);
    assert_eq!(artwork(&mut h, id), original);
    assert_eq!(app(&mut h).root_project(), &trimmed);
    check(&mut h, Time::from_millis(300), 4, 255);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
}
