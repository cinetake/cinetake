//! Generated focal SVG uses the ordinary import, opaque-stop controls and renderer.
use super::*;
use ct_model::svg::SvgGradientSpread;

fn pixels(h: &mut Harness<'static, Option<EditorApp>>, at: Time, red: u8) {
    app(h).set_selection(Vec::new());
    app(h).state.playhead = at;
    settle(h);
    let history = app(h).doc.editor.undo_id();
    let frame = ct_engine::export::render_frame(app(h).root_project(), at, [80, 64], None).unwrap();
    let canvas = h.render().unwrap();
    let rect = app(h).state.canvas.last_view;
    // Fixed source C=(40,32),R=32,F=(32,32). At pixel center P, solve
    // |P-F-t(C-F)|^2=(tR)^2 independently: q=R^2-|C-F|^2=960,
    // d=(P-F).(C-F), t=(sqrt(d*d+q*|P-F|^2)-d)/q. Pad caps t at1.
    // Four interior points and one pad point, fixed before execution. Existing
    // sRGB interpolation bounds stay2 frame levels/3 scaled-canvas levels.
    for (x, y) in [(16usize, 32usize), (32, 32), (56, 32), (40, 16), (2, 2)] {
        let dx = x as f64 + 0.5 - 32.0;
        let dy = y as f64 + 0.5 - 32.0;
        let dot = 8.0 * dx;
        let t = (((dot * dot + 960.0 * (dx * dx + dy * dy)).sqrt() - dot) / 960.0).min(1.0);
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
            "focal frame ({x},{y}): {actual:?} versus {expected:?}"
        );
        let shown = canvas
            .get_pixel(
                (rect.left() + rect.width() * (x as f32 + 0.5) / 80.0) as u32,
                (rect.top() + rect.height() * (y as f32 + 0.5) / 64.0) as u32,
            )
            .0;
        assert!(
            shown
                .into_iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 3),
            "focal canvas ({x},{y}): {shown:?} versus {expected:?}"
        );
    }
    assert_eq!(app(h).doc.editor.undo_id(), history);
}

#[test]
fn svg_focal_import_stop_rgb_reset_undo_reopen_and_shared_pixels_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("off-center-radial.svg");
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="64"><defs><radialGradient id="r" gradientUnits="userSpaceOnUse" cx="40" cy="32" r="32" fx="32" fy="32"><stop offset="0" stop-color="#ff0000"/><stop offset="1" stop-color="#0000ff"/></radialGradient><rect id="tile" width="80" height="64" fill="url(#r)" stroke="url(#r)" stroke-width="2"/></defs><use href="#tile"/></svg>"##;
    std::fs::write(&source, svg).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 900.0));
    settle(&mut h);
    app(&mut h)
        .edit("Generated off-center radial canvas", |project| {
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
    assert_eq!(original.shapes.len(), 1);
    assert_eq!(
        original.gradients.len(),
        2,
        "fill and stroke own independent focal stops"
    );
    let gradient = original.shapes[0].fill.unwrap().paint.gradient.unwrap();
    let radial = original.gradients[gradient].as_radial().unwrap();
    assert_eq!(radial.center, [40.0, 32.0]);
    assert_eq!(radial.radius, 32.0);
    assert_eq!(radial.focal, Some([32.0, 32.0]));
    let stroke_gradient = original.shapes[0].stroke.unwrap().paint.gradient.unwrap();
    assert_ne!(gradient, stroke_gradient);
    assert_eq!(
        original.gradients[stroke_gradient],
        original.gradients[gradient]
    );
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
    assert_eq!(imported.required_version(), 40);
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
        "the focal stop uses the same opaque RGB control"
    );
    h.query_all_by_role(Role::SpinButton)
        .find(|node| {
            node.accesskit_node()
                .value()
                .is_some_and(|value| value.starts_with("R "))
        })
        .expect("actual focal stop red channel")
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
    let path = directory.path().join("embedded-focal.ctproj");
    app(&mut h).doc.save_as(&path).unwrap();
    let mut lower: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(lower["version"], 40);
    lower["version"] = 39.into();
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
    screenshot(&mut h, "phase13-svg-focal-stops");
}
