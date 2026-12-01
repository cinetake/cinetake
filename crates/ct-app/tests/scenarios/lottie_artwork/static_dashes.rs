//! Generated dash animation through real import/paint/Reset/history and save.
use super::*;
use ct_model::Time;

#[test]
fn lottie_static_dashes_import_animated_stroke_override_reset_undo_reopen_and_frame_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("static-dash-animation.json");
    let value = serde_json::json!({"v":"5.12.2","fr":10,"ip":0,"op":20,"w":80,"h":32,"layers":[{
        "ty":4,"ip":0,"op":20,"ks":{"p":{"a":1,"k":[{"t":0,"s":[0,0],"h":1},{"t":10,"s":[8,0]}]}},"shapes":[
            {"ty":"sh","ks":{"a":0,"k":{"v":[[4,12],[60,12]],"i":[[0,0],[0,0]],"o":[[0,0],[0,0]],"c":false}}},
            {"ty":"st","c":{"a":1,"k":[{"t":0,"s":[1,0,0],"h":1},{"t":10,"s":[0,0,1]}]},"o":{"a":0,"k":100},"w":{"a":0,"k":4},"lc":1,"d":[{"n":"d","v":{"a":0,"k":8}},{"n":"g","v":{"a":0,"k":4}},{"n":"o","v":{"a":0,"k":2}}]}
        ]
    }]});
    let bytes = serde_json::to_vec(&value).unwrap();
    std::fs::write(&source, &bytes).unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 960.0));
    settle(&mut h);
    app(&mut h)
        .edit("Generated dashed animation canvas", |project| {
            project.settings.canvas = [80, 32];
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
    let dash = original.layers[0].shapes[0].stroke.unwrap().dash.unwrap();
    assert_eq!(dash.lengths(), &[8.0, 4.0]);
    assert_eq!(dash.offset(), 2.0);
    assert_eq!(original.layers[0].paint_tracks.len(), 1);
    let imported = app(&mut h).root_project().clone();
    assert_eq!(imported.required_version(), 29);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);

    fn check(h: &mut Harness<'static, Option<EditorApp>>, at: Time, shift: usize, color: [u8; 4]) {
        let history = app(h).doc.editor.undo_id();
        app(h).set_selection(Vec::new());
        app(h).state.playhead = at;
        settle(h);
        let frame =
            ct_engine::export::render_frame(app(h).root_project(), at, [80, 32], None).unwrap();
        let rect = app(h).state.canvas.last_view;
        let canvas = h.render().unwrap();
        // Local path starts at 4; offset 2 leaves six on-pixels, then a four-unit
        // gap. Layer translation moves the complete unchanged source pattern.
        for (x, on) in [
            (6 + shift, true),
            (12 + shift, false),
            (18 + shift, true),
            (24 + shift, false),
        ] {
            let expected = if on { color } else { [0, 0, 0, 255] };
            let offset = (12 * 80 + x) * 4;
            assert_eq!(
                &frame[offset..offset + 4],
                &expected,
                "frame at {at:?}, x={x}"
            );
            let shown = canvas
                .get_pixel(
                    (rect.left() + rect.width() * (x as f32 + 0.5) / 80.0) as u32,
                    (rect.top() + rect.height() * 12.5 / 32.0) as u32,
                )
                .0;
            assert!(
                shown
                    .into_iter()
                    .zip(expected)
                    .all(|(a, b)| a.abs_diff(b) <= 2),
                "canvas at {at:?}, x={x}: {shown:?}"
            );
        }
        assert_eq!(app(h).doc.editor.undo_id(), history);
    }
    check(&mut h, Time::from_millis(0), 0, [255, 0, 0, 255]);
    check(&mut h, Time::from_millis(999), 0, [255, 0, 0, 255]);
    check(&mut h, Time::from_millis(1000), 8, [0, 0, 255, 255]);
    app(&mut h)
        .edit("Generated trimmed 2x dashed clip", |project| {
            let at = project.timeline.find(id).unwrap();
            let clip = &mut project.timeline.tracks[at.track].clips[at.index];
            clip.source_in = Time::from_millis(400);
            clip.duration = Time::from_millis(600);
            clip.speed = ct_model::Speed::from_ppm(2_000_000);
            Ok(())
        })
        .unwrap();
    let trimmed = app(&mut h).root_project().clone();
    check(&mut h, Time::from_millis(100), 0, [255, 0, 0, 255]);
    check(
        &mut h,
        Time::from_millis(300) - Time(1),
        0,
        [255, 0, 0, 255],
    );
    check(&mut h, Time::from_millis(300), 8, [0, 0, 255, 255]);
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    let label = ct_i18n::tr!("lottie-paint-stroke", layer = 1_i64, number = 1_i64);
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
        .expect("real dashed stroke red channel")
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
        .stroke
        .as_mut()
        .unwrap()
        .paint
        .override_color = Some([128, 0, 0, 255]);
    assert_eq!(artwork(&mut h, id), expected);
    assert_eq!(
        expected.layers[0].shapes[0].stroke.unwrap().dash,
        Some(dash)
    );
    let edited = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &trimmed);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    check(&mut h, Time::from_millis(100), 0, [128, 0, 0, 255]);
    check(&mut h, Time::from_millis(300), 8, [128, 0, 0, 255]);
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
    let saved = directory.path().join("embedded-dashed-animation.ctproj");
    app(&mut h).doc.save_as(&saved).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(&saved).unwrap()).unwrap()["version"],
        29
    );
    std::fs::remove_file(&source).unwrap();
    app(&mut h).doc = ct_app::document::Document::open(&saved).unwrap();
    assert_eq!(app(&mut h).root_project(), &edited);
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    let reset = format!("{}: {}", ct_i18n::tr("svg-reset-color"), label);
    h.get_by_role_and_label(Role::Button, &reset).scroll_to_me();
    settle(&mut h);
    h.get_by_role_and_label(Role::Button, &reset).click();
    settle(&mut h);
    assert_eq!(artwork(&mut h, id), original);
    assert_eq!(app(&mut h).root_project(), &trimmed);
    check(&mut h, Time::from_millis(100), 0, [255, 0, 0, 255]);
    check(&mut h, Time::from_millis(300), 8, [0, 0, 255, 255]);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &trimmed);
    app(&mut h).doc.save_as(&saved).unwrap();
    let reopened = ct_app::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &trimmed);
    assert_eq!(reopened.root_project().required_version(), 29);
}
