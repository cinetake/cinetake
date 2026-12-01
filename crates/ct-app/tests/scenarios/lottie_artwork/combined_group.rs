use super::*;

#[test]
fn lottie_combined_group35_import_colors_reset_history_reopen_trim2x_and_zero_error_recovery_scenario()
 {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("combined-group.json");
    let leaf = |x, color| serde_json::json!({"ty":"gr","it":[{"ty":"rc","p":{"a":0,"k":[2,1]},"s":{"a":0,"k":[4,2]},"r":{"a":0,"k":0}},{"ty":"fl","c":color,"o":{"a":0,"k":100}},{"ty":"tr","p":{"a":0,"k":[x,2]},"s":{"a":0,"k":[300,600]}}]});
    let blue = serde_json::json!({"a":1,"k":[{"t":0,"s":[0,0,1],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[0,1,0]}]});
    let json=serde_json::json!({"v":"5.12.2","w":40,"h":20,"ip":0,"op":20,"fr":10,"layers":[{"ty":4,"ip":0,"op":20,"ks":{"o":{"a":0,"k":50}},"shapes":[
        {"ty":"gr","it":[leaf(12,blue),leaf(5,serde_json::json!({"a":0,"k":[1,0,0,1]})),{"ty":"tr","p":{"a":1,"k":[{"t":0,"s":[0,0],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[8,0]}]},"o":{"a":1,"k":[{"t":0,"s":[100],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[50]}]}}]},
        {"ty":"gr","it":[{"ty":"rc","p":{"a":0,"k":[37,2]},"s":{"a":0,"k":[4,4]},"r":{"a":0,"k":0}},{"ty":"fl","c":{"a":0,"k":[0,1,0,1]}},{"ty":"tr","o":{"a":0,"k":25}}]}
    ]}]}).to_string();
    std::fs::write(&source, &json).unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 960.0));
    settle(&mut h);
    app(&mut h)
        .edit("Generated combined-group canvas", |project| {
            project.settings.canvas = [40, 20];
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
    assert_eq!(imported.required_version(), 35);
    assert!(original.uses_combined_group_animation());
    assert_eq!(
        (
            original.layers[0].transform_groups[0].first_shape,
            original.layers[0].transform_groups[0].end_shape
        ),
        (1, 3)
    );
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
        red: u8,
        front: [u8; 4],
    ) {
        let undo = app(h).doc.editor.undo_id();
        app(h).set_selection(Vec::new());
        app(h).state.playhead = at;
        settle(h);
        assert!(app(h).scene_cache.lottie_sample_error().is_none());
        let frame =
            ct_engine::export::render_frame(app(h).root_project(), at, [40, 20], None).unwrap();
        let rect = app(h).state.canvas.last_view;
        let canvas = h.render().unwrap();
        for (x, y, expected) in [
            (x, 8, [red, 0, 0, 255]),
            (x + 8, 8, front),
            (x + 16, 8, front),
            (37, 2, [0, 32, 0, 255]),
        ] {
            let index = (y * 40 + x) * 4;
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
                    (rect.left() + rect.width() * x as f32 / 40.0) as u32,
                    (rect.top() + rect.height() * y as f32 / 20.0) as u32,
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
    check(&mut h, ct_model::Time::ZERO, 6, 128, [0, 0, 128, 255]);
    check(
        &mut h,
        ct_model::Time::from_millis(500),
        10,
        96,
        [0, 48, 48, 255],
    );
    check(
        &mut h,
        ct_model::Time::from_millis(1000),
        14,
        64,
        [0, 64, 0, 255],
    );
    assert_eq!(app(&mut h).root_project(), &imported);
    app(&mut h)
        .edit("Generated trimmed double-speed combined group", |project| {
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
        10,
        96,
        [0, 48, 48, 255],
    );
    check(
        &mut h,
        ct_model::Time::from_millis(300),
        14,
        64,
        [0, 64, 0, 255],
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
        10,
        96,
        [75, 0, 96, 255],
    );
    check(
        &mut h,
        ct_model::Time::from_millis(300),
        14,
        64,
        [50, 0, 64, 255],
    );
    assert_eq!(std::fs::read(&source).unwrap(), json.as_bytes());
    let path = directory.path().join("embedded-combined-group.ctproj");
    app(&mut h).doc.save_as(&path).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(&path).unwrap()).unwrap()["version"],
        35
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
        10,
        96,
        [0, 48, 48, 255],
    );
    check(
        &mut h,
        ct_model::Time::from_millis(300),
        14,
        64,
        [0, 64, 0, 255],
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
    assert_eq!(reopened.root_project().required_version(), 35);
    let saved_bytes = std::fs::read(&path).unwrap();
    let good = app(&mut h).root_project().clone();
    app(&mut h)
        .edit(
            "Generated invalid-visible zero-hidden valid-again group sample",
            |project| {
                use ct_model::lottie::{LottieEase, LottieKey, LottieTrack};
                let at = project.timeline.find(id).unwrap();
                let ClipSource::Lottie(artwork) =
                    &mut project.timeline.tracks[at.track].clips[at.index].source
                else {
                    panic!()
                };
                let artwork = std::sync::Arc::make_mut(artwork);
                artwork.layers[0].shapes[1].transform = [1_000_000.0, 0.0, 0.0, 1.0, 0.0, 8.0];
                let transform = &mut artwork.layers[0].transform_groups[0].transform;
                transform.anchor = [0.0, 0.0];
                transform.position = LottieTrack::Static([0.0, 0.0]);
                transform.rotation = LottieTrack::Static(0.0);
                transform.scale = LottieTrack::Keyframes(vec![
                    LottieKey {
                        frame: 0.0,
                        value: [100.0, 100.0],
                        easing: LottieEase::Hold,
                    },
                    LottieKey {
                        frame: 5.0,
                        value: [100.0001, 100.0],
                        easing: LottieEase::Hold,
                    },
                    LottieKey {
                        frame: 15.0,
                        value: [100.0, 100.0],
                        easing: LottieEase::Hold,
                    },
                ]);
                artwork.layers[0].opacity_groups[1].opacity_track =
                    Some(LottieTrack::Keyframes(vec![
                        LottieKey {
                            frame: 0.0,
                            value: 100.0,
                            easing: LottieEase::Hold,
                        },
                        LottieKey {
                            frame: 10.0,
                            value: 0.0,
                            easing: LottieEase::Hold,
                        },
                        LottieKey {
                            frame: 15.0,
                            value: 100.0,
                            easing: LottieEase::Hold,
                        },
                    ]));
                Ok(())
            },
        )
        .unwrap();
    let seam = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    app(&mut h).set_selection(Vec::new());
    let message = ct_i18n::tr("lottie-group-sample-unavailable");
    for (millis, frame, visible) in [
        (0, 4, true),
        (50, 5, false),
        (300, 10, false),
        (550, 15, true),
    ] {
        let at = ct_model::Time::from_millis(millis);
        app(&mut h).state.playhead = at;
        settle(&mut h);
        let result =
            ct_engine::export::render_frame(app(&mut h).root_project(), at, [40, 20], None);
        if frame == 5 {
            assert!(
                h.query_by_label(&message).is_some(),
                "visible invalid group exposes existing notice"
            );
            assert_eq!(
                app(&mut h)
                    .scene_cache
                    .lottie_sample_error()
                    .unwrap()
                    .source_frame,
                frame
            );
            assert!(matches!(
                result,
                Err(ct_engine::export::ExportError::LottieSample(_))
            ));
        } else {
            assert!(
                h.query_by_label(&message).is_none(),
                "zero-hidden and next-valid frames clear refusal"
            );
            assert!(app(&mut h).scene_cache.lottie_sample_error().is_none());
            let rgba = result.unwrap();
            let pixel = |x: usize, y: usize| &rgba[(y * 40 + x) * 4..(y * 40 + x) * 4 + 4];
            let red = if visible { 128 } else { 0 };
            assert!(
                pixel(6, 9)
                    .iter()
                    .zip([red, 0, 0, 255])
                    .all(|(a, b)| a.abs_diff(b) <= 1)
            );
            assert!(
                pixel(37, 2)
                    .iter()
                    .zip([0, 32, 0, 255])
                    .all(|(a, b)| a.abs_diff(b) <= 1),
                "outside sibling survives sampled-zero group"
            );
        }
        assert_eq!(app(&mut h).root_project(), &seam);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    }
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &good);
    assert_eq!(std::fs::read(&path).unwrap(), saved_bytes);
}
