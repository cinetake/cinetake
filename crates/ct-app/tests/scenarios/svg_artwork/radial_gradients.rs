//! Generated radial SVG uses the ordinary import, opaque-stop controls and renderer.
use super::*;
use ct_model::svg::SvgGradientSpread;

fn pixels(h: &mut Harness<'static, Option<EditorApp>>, at: Time, red: u8) {
    app(h).set_selection(Vec::new());
    app(h).state.playhead = at;
    settle(h);
    let history = app(h).doc.editor.undo_id();
    let frame = ct_engine::export::render_frame(app(h).root_project(), at, [64, 48], None).unwrap();
    let canvas = h.render().unwrap();
    let rect = app(h).state.canvas.last_view;
    // Fixed interior pixel centers and one pad point. The independent source-space
    // oracle is t = distance((x+.5,y+.5),(32,24))/20, with opaque sRGB interpolation.
    // Bounds are declared before execution:2 frame levels,3 scaled-canvas levels.
    for (x, y) in [(32usize, 24usize), (42, 24), (32, 34), (24, 24), (2, 2)] {
        let dx = x as f64 + 0.5 - 32.0;
        let dy = y as f64 + 0.5 - 24.0;
        let t = (dx.hypot(dy) / 20.0).min(1.0);
        let expected = [
            (f64::from(red) * (1.0 - t)).round() as u8,
            0,
            (255.0 * t).round() as u8,
            255,
        ];
        let offset = (y * 64 + x) * 4;
        let actual = &frame[offset..offset + 4];
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2),
            "radial frame ({x},{y}): {actual:?} versus {expected:?}"
        );
        let shown = canvas
            .get_pixel(
                (rect.left() + rect.width() * (x as f32 + 0.5) / 64.0) as u32,
                (rect.top() + rect.height() * (y as f32 + 0.5) / 48.0) as u32,
            )
            .0;
        assert!(
            shown
                .into_iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 3),
            "radial canvas ({x},{y}): {shown:?} versus {expected:?}"
        );
    }
    assert_eq!(app(h).doc.editor.undo_id(), history);
}

#[test]
fn svg_radial_import_stop_rgb_reset_undo_reopen_and_shared_pixels_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("concentric-radial.svg");
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="48"><defs><radialGradient id="r" gradientUnits="userSpaceOnUse" cx="32" cy="24" r="20"><stop offset="0" stop-color="#ff0000"/><stop offset="1" stop-color="#0000ff"/></radialGradient></defs><rect width="64" height="48" fill="url(#r)"/></svg>"##;
    std::fs::write(&source, svg).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 900.0));
    settle(&mut h);
    app(&mut h)
        .edit("Generated concentric radial canvas", |project| {
            project.settings.canvas = [64, 48];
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
    assert_eq!(original.viewport, [64, 48]);
    assert_eq!(original.shapes.len(), 1);
    assert_eq!(original.gradients.len(), 1);
    let gradient = original.shapes[0].fill.unwrap().paint.gradient.unwrap();
    let radial = original.gradients[gradient].as_radial().unwrap();
    assert_eq!(radial.center, [32.0, 24.0]);
    assert_eq!(radial.radius, 20.0);
    assert_eq!(
        original.gradients[gradient].spread(),
        SvgGradientSpread::Pad
    );
    assert_eq!(
        original.gradients[gradient].stops()[0].original,
        [255, 0, 0, 255]
    );
    assert_eq!(
        original.gradients[gradient].stops()[1].original,
        [0, 0, 255, 255]
    );
    assert_eq!(app(&mut h).state.selection, vec![id]);
    assert!(app(&mut h).root_project().media.is_empty());
    let imported = app(&mut h).root_project().clone();
    let clip = imported.timeline.clip(id).unwrap();
    assert_eq!(clip.start, start);
    assert_eq!(clip.duration, Time::from_millis(5000));
    assert_eq!(clip.source_in, Time::ZERO);
    assert_eq!(clip.source_len, None);
    assert_eq!(imported.required_version(), 39);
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
    assert!(
        !h.query_all_by_role(Role::SpinButton).any(|node| node
            .accesskit_node()
            .value()
            .is_some_and(|value| value.starts_with("A "))),
        "the radial stop uses the same opaque RGB control"
    );
    h.query_all_by_role(Role::SpinButton)
        .find(|node| {
            node.accesskit_node()
                .value()
                .is_some_and(|value| value.starts_with("R "))
        })
        .expect("actual radial stop red channel")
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
    let edited = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(
        app(&mut h).root_project(),
        &imported,
        "one stop gesture is one Undo"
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
    let path = directory.path().join("embedded-radial.ctproj");
    app(&mut h).doc.save_as(&path).unwrap();
    let mut lower: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(lower["version"], 39);
    lower["version"] = 38.into();
    assert!(ct_model::Project::from_json(&serde_json::to_string(&lower).unwrap(), None).is_err());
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
    screenshot(&mut h, "phase13-svg-radial-stops");
}
