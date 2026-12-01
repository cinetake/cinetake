//! Authored linear transform uses the ordinary import/stop controls and renderer.
use super::*;

fn pixels(h: &mut Harness<'static, Option<EditorApp>>, at: Time, red: u8) {
    app(h).set_selection(Vec::new());
    app(h).state.playhead = at;
    settle(h);
    let history = app(h).doc.editor.undo_id();
    let frame = ct_engine::export::render_frame(app(h).root_project(), at, [80, 64], None).unwrap();
    let canvas = h.render().unwrap();
    let rect = app(h).state.canvas.last_view;
    // Literal inverse-transpose ramp q=[1/48,-1/48], start=[8,12].
    // Pixel centers cancel: t=(x-y+4)/48. Fixed bounds:2 frame/3 canvas levels.
    for (x, y) in [(12usize, 12usize), (24, 12), (48, 12), (72, 12), (24, 48)] {
        let t = ((x as f64 - y as f64 + 4.0) / 48.0).clamp(0.0, 1.0);
        let expected = [
            (f64::from(red) * (1.0 - t)).round() as u8,
            0,
            (255.0 * t).round() as u8,
            255,
        ];
        let offset = (y * 80 + x) * 4;
        let actual = &frame[offset..offset + 4];
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2),
            "transformed frame ({x},{y}): {actual:?} vs {expected:?}"
        );
        let actual = canvas
            .get_pixel(
                (rect.left() + rect.width() * (x as f32 + 0.5) / 80.0) as u32,
                (rect.top() + rect.height() * (y as f32 + 0.5) / 64.0) as u32,
            )
            .0;
        assert!(
            actual
                .into_iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 3),
            "transformed canvas ({x},{y}): {actual:?} vs {expected:?}"
        );
    }
    assert_eq!(app(h).doc.editor.undo_id(), history);
}

#[test]
fn svg_linear_transform_import_rgb_reset_undo_embedded_reopen_and_pixels_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("sheared-linear-gradient.svg");
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="64"><defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="32" y2="0" gradientTransform="matrix(2 .5 1 1 8 12)"><stop offset="0" stop-color="red"/><stop offset="1" stop-color="blue"/></linearGradient></defs><rect width="80" height="64" fill="url(#g)" stroke="url(#g)" stroke-width="2"/></svg>"##;
    std::fs::write(&source, svg).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 900.0));
    settle(&mut h);
    app(&mut h)
        .edit("Generated transformed linear canvas", |project| {
            project.settings.canvas = [80, 64];
            project.settings.background = [0, 0, 0, 255];
            Ok(())
        })
        .unwrap();
    let start = Time::from_millis(700) + Time(13);
    app(&mut h).state.playhead = start;
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let id = ct_app::svg_artwork::import_file(app(&mut h), &source).unwrap();
    settle(&mut h);
    let original = artwork(&mut h, id);
    assert_eq!(original.viewport, [80, 64]);
    assert_eq!(original.gradients.len(), 2);
    let gradient = original.shapes[0].fill.unwrap().paint.gradient.unwrap();
    let stroke = original.shapes[0].stroke.unwrap().paint.gradient.unwrap();
    assert_ne!(gradient, stroke);
    for value in &original.gradients {
        let linear = value.as_linear().unwrap();
        assert_eq!(linear.start, [8.0, 12.0]);
        for (actual, expected) in linear.end.into_iter().zip([32.0, -12.0]) {
            assert!((actual - expected).abs() <= 1.0e-12);
        }
    }
    assert!(app(&mut h).root_project().media.is_empty());
    let imported = app(&mut h).root_project().clone();
    assert_eq!(imported.required_version(), 36);
    assert_eq!(imported.timeline.clip(id).unwrap().start, start);
    assert_eq!(
        imported.timeline.clip(id).unwrap().duration,
        Time::from_millis(5000)
    );
    let import_history = app(&mut h).doc.editor.undo_id();
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
    let at = start + Time::from_millis(500);
    pixels(&mut h, at, 255);

    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    let paint = ct_i18n::tr!("svg-paint-fill", number = 1_i64);
    let label = ct_i18n::tr!("svg-gradient-stop", paint = paint, number = 1_i64);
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
        .expect("actual transformed stop red control")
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
    expected.gradients[gradient].stops_mut()[0].override_color = Some([128, 0, 0, 255]);
    assert_eq!(artwork(&mut h, id), expected);
    assert_eq!(
        artwork(&mut h, id).gradients[stroke],
        original.gradients[stroke]
    );
    let edited = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(
        app(&mut h).root_project(),
        &imported,
        "one RGB gesture, one Undo"
    );
    assert_eq!(app(&mut h).doc.editor.undo_id(), import_history);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    pixels(&mut h, at, 128);

    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    let reset = format!("{}: {}", ct_i18n::tr("svg-reset-color"), label);
    h.get_by_role_and_label(Role::Button, &reset).scroll_to_me();
    settle(&mut h);
    h.get_by_role_and_label(Role::Button, &reset).click();
    settle(&mut h);
    assert_eq!(artwork(&mut h, id), original);
    pixels(&mut h, at, 255);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(
        app(&mut h).root_project(),
        &edited,
        "Reset has one ordinary Undo"
    );
    let path = directory.path().join("embedded-linear-transform.ctproj");
    app(&mut h).doc.save_as(&path).unwrap();
    let saved = std::fs::read(&path).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(json["version"], 36);
    assert!(
        !std::str::from_utf8(&saved)
            .unwrap()
            .contains("gradientTransform")
    );
    assert_eq!(std::fs::read(&source).unwrap(), svg);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    std::fs::remove_file(&source).unwrap();
    app(&mut h).doc = ct_app::document::Document::open(&path).unwrap();
    assert_eq!(app(&mut h).root_project(), &edited);
    assert_eq!(artwork(&mut h, id), expected);
    pixels(&mut h, at, 128);
}
