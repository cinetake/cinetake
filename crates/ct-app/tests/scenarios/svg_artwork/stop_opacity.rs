//! Imported stop opacity remains distinct from the ordinary opaque RGB controls.
use super::*;

fn pixels(h: &mut Harness<'static, Option<EditorApp>>, at: Time, red: u8) {
    app(h).set_selection(Vec::new());
    app(h).state.playhead = at;
    settle(h);
    let history = app(h).doc.editor.undo_id();
    let frame = ct_engine::export::render_frame(app(h).root_project(), at, [64, 48], None).unwrap();
    let canvas = h.render().unwrap();
    let rect = app(h).state.canvas.last_view;
    // Fixed pixel centers: the linear axis is(.5,0)..(32.5,0), and the
    // concentric radial center/radius is(32.5,36.5)/16. Stops interpolate
    // unpremultiplied sRGB and separate alpha before source-over on[24,48,72].
    // Radial fill opacity and group opacity each multiply alpha once. These
    // source-literal probes/bounds precede execution:2 frame/3 canvas levels.
    for (x, y, t, first_red, opacity) in [
        (8usize, 12usize, 0.25, red, 1.0),
        (16, 12, 0.5, red, 1.0),
        (24, 12, 0.75, red, 1.0),
        (32, 36, 0.0, 255, 0.25),
        (40, 36, 0.5, 255, 0.25),
        (44, 36, 0.75, 255, 0.25),
    ] {
        let alpha = (0.123456789 * (1.0 - t) + 0.7654321 * t) * opacity;
        let expected = [
            (f64::from(first_red) * (1.0 - t) * alpha + 24.0 * (1.0 - alpha)).round() as u8,
            (48.0 * (1.0 - alpha)).round() as u8,
            (255.0 * t * alpha + 72.0 * (1.0 - alpha)).round() as u8,
            255,
        ];
        let offset = (y * 64 + x) * 4;
        let actual = &frame[offset..offset + 4];
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2),
            "stop-opacity frame ({x},{y}): {actual:?} versus {expected:?}"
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
            "stop-opacity canvas ({x},{y}): {shown:?} versus {expected:?}"
        );
    }
    assert_eq!(app(h).doc.editor.undo_id(), history);
}

#[test]
fn svg_stop_opacity_import_rgb_reset_undo_embedded_reopen_and_shared_pixels_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("stop-opacity.svg");
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="48"><defs><linearGradient id="l" gradientUnits="userSpaceOnUse" x1=".5" y1="0" x2="32.5" y2="0"><stop offset="0" stop-color="red" stop-opacity=".123456789"/><stop offset="1" stop-color="blue" stop-opacity=".7654321"/></linearGradient><radialGradient id="r" gradientUnits="userSpaceOnUse" cx="32.5" cy="36.5" r="16"><stop offset="0" stop-color="red" stop-opacity=".123456789"/><stop offset="1" stop-color="blue" stop-opacity=".7654321"/></radialGradient></defs><rect width="64" height="24" fill="url(#l)"/><g opacity=".5"><rect y="24" width="64" height="24" fill="url(#r)" fill-opacity=".5"/></g></svg>"##;
    std::fs::write(&source, svg).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 900.0));
    settle(&mut h);
    app(&mut h)
        .edit("Generated stop-opacity canvas", |project| {
            project.settings.canvas = [64, 48];
            project.settings.background = [24, 48, 72, 255];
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
    assert_eq!(original.shapes.len(), 2);
    assert_eq!(original.gradients.len(), 2);
    let gradient = original.shapes[0].fill.unwrap().paint.gradient.unwrap();
    let radial = original.shapes[1].fill.unwrap().paint.gradient.unwrap();
    assert_ne!(gradient, radial);
    assert!(original.gradients[gradient].as_linear().is_some());
    assert!(original.gradients[radial].as_radial().is_some());
    for value in &original.gradients {
        assert_eq!(value.stops()[0].opacity, Some(0.123456789));
        assert_eq!(value.stops()[1].opacity, Some(0.7654321));
        assert_eq!(value.stops()[0].color(), [255, 0, 0, 255]);
        assert_eq!(value.stops()[1].color(), [0, 0, 255, 255]);
    }
    assert_eq!(original.shapes[1].fill.unwrap().paint.opacity, 0.5);
    assert_eq!(
        original.opacity_groups,
        vec![ct_model::svg::SvgOpacityGroup {
            first_shape: 1,
            end_shape: 2,
            opacity: 0.5,
        }]
    );
    assert_eq!(app(&mut h).state.selection, vec![id]);
    assert!(app(&mut h).root_project().media.is_empty());
    let imported = app(&mut h).root_project().clone();
    let clip = imported.timeline.clip(id).unwrap();
    assert_eq!(clip.start, start);
    assert_eq!(clip.duration, Time::from_millis(5000));
    assert_eq!(clip.source_in, Time::ZERO);
    assert_eq!(clip.source_len, None);
    assert_eq!(imported.required_version(), 41);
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
        "retained stop opacity does not add an alpha editor"
    );
    h.query_all_by_role(Role::SpinButton)
        .find(|node| {
            node.accesskit_node()
                .value()
                .is_some_and(|value| value.starts_with("R "))
        })
        .expect("actual stop-opacity red channel")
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
    assert_eq!(
        artwork(&mut h, id),
        expected,
        "RGB changes only its override"
    );
    let edited = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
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
    assert_eq!(
        artwork(&mut h, id),
        original,
        "Reset retains both stop opacities"
    );
    pixels(&mut h, at, 255);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    let path = directory.path().join("embedded-stop-opacity.ctproj");
    app(&mut h).doc.save_as(&path).unwrap();
    let mut lower: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(lower["version"], 41);
    lower["version"] = 40.into();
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
    screenshot(&mut h, "phase13-svg-stop-opacity");
}
