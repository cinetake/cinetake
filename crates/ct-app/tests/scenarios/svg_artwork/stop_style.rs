//! Inline stop declarations normalize into the existing editable gradient paints.
use super::*;

fn pixels(h: &mut Harness<'static, Option<EditorApp>>, red: u8) {
    app(h).set_selection(Vec::new());
    let at = Time::from_millis(500);
    app(h).state.playhead = at;
    settle(h);
    let history = app(h).doc.editor.undo_id();
    let frame = ct_engine::export::render_frame(app(h).root_project(), at, [64, 32], None).unwrap();
    let canvas = h.render().unwrap();
    let rect = app(h).state.canvas.last_view;
    // Two interior pad points, away from the x16..48 ramp and shape edges.
    // Inline style wins: red*.25 over black, blue*.75 over black. Fixed
    // pre-execution bounds:2 frame levels/3 scaled-canvas levels.
    for (x, expected) in [(8usize, [red, 0, 0, 255]), (56, [0, 0, 191, 255])] {
        let offset = (16 * 64 + x) * 4;
        let actual = &frame[offset..offset + 4];
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2),
            "stop-style frame x={x}: {actual:?} versus {expected:?}"
        );
        let shown = canvas
            .get_pixel(
                (rect.left() + rect.width() * (x as f32 + 0.5) / 64.0) as u32,
                (rect.top() + rect.height() * 16.5 / 32.0) as u32,
            )
            .0;
        assert!(
            shown
                .into_iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 3),
            "stop-style canvas x={x}: {shown:?} versus {expected:?}"
        );
    }
    assert_eq!(app(h).doc.editor.undo_id(), history);
}

#[test]
fn svg_inline_stop_style_import_rgb_reset_undo_reopen_and_shared_pixels_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("inline-stops.svg");
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="32"><defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="16" y1="0" x2="48" y2="0"><stop offset="0" style=" stop-color:lime; stop-opacity:.5; stop-color:red; stop-opacity:.25; " stop-color="blue" stop-opacity=".9"/><stop offset="1" style="stop-color:blue;stop-opacity:.75;"/></linearGradient></defs><rect width="64" height="32" fill="url(#g)"/></svg>"##;
    std::fs::write(&source, svg).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 900.0));
    settle(&mut h);
    app(&mut h)
        .edit("Generated inline-stop canvas", |project| {
            project.settings.canvas = [64, 32];
            project.settings.background = [0, 0, 0, 255];
            Ok(())
        })
        .unwrap();
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let id = ct_app::svg_artwork::import_file(app(&mut h), &source).unwrap();
    settle(&mut h);
    let original = artwork(&mut h, id);
    assert_eq!(original.shapes.len(), 1);
    assert_eq!(original.gradients.len(), 1);
    let gradient = original.shapes[0].fill.unwrap().paint.gradient.unwrap();
    let stops = original.gradients[gradient].stops();
    assert_eq!(stops[0].original, [255, 0, 0, 255]);
    assert_eq!(stops[0].opacity, Some(0.25));
    assert_eq!(stops[1].original, [0, 0, 255, 255]);
    assert_eq!(stops[1].opacity, Some(0.75));
    assert!(stops.iter().all(|stop| stop.override_color.is_none()));
    assert!(app(&mut h).root_project().media.is_empty());
    let imported = app(&mut h).root_project().clone();
    assert_eq!(imported.required_version(), 41);
    let import_history = app(&mut h).doc.editor.undo_id();
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
    pixels(&mut h, 64);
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
        .expect("actual inline-style stop red channel")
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
    assert_eq!(app(&mut h).root_project(), &imported);
    assert_eq!(app(&mut h).doc.editor.undo_id(), import_history);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    pixels(&mut h, 32);
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    let reset = format!("{}: {}", ct_i18n::tr("svg-reset-color"), label);
    h.get_by_role_and_label(Role::Button, &reset).scroll_to_me();
    settle(&mut h);
    h.get_by_role_and_label(Role::Button, &reset).click();
    settle(&mut h);
    assert_eq!(artwork(&mut h, id), original);
    pixels(&mut h, 64);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    let saved = directory.path().join("embedded-inline-stops.ctproj");
    app(&mut h).doc.save_as(&saved).unwrap();
    assert_eq!(std::fs::read(&source).unwrap(), svg);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    std::fs::remove_file(&source).unwrap();
    app(&mut h).doc = ct_app::document::Document::open(&saved).unwrap();
    assert_eq!(app(&mut h).root_project(), &edited);
    assert_eq!(artwork(&mut h, id), expected);
    pixels(&mut h, 32);
}
