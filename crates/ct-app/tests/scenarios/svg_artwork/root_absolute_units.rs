//! Physical root dimensions normalize to embedded pixels on the ordinary route.
use super::*;

fn pixels(h: &mut Harness<'static, Option<EditorApp>>, at: Time, red: u8) {
    let history = app(h).doc.editor.undo_id();
    app(h).set_selection(Vec::new());
    app(h).state.playhead = at;
    settle(h);
    let frame = ct_engine::export::render_frame(app(h).root_project(), at, [96, 48], None).unwrap();
    let rect = app(h).state.canvas.last_view;
    let canvas = h.render().unwrap();
    for (x, y, expected) in [
        (16, 24, [red, 0, 0, 255]),
        (48, 24, [0, 0, 255, 255]),
        (80, 24, [0, 0, 255, 255]),
        (0, 0, [0, 0, 0, 255]),
        (92, 24, [0, 0, 0, 255]),
    ] {
        let offset = (y * 96 + x) * 4;
        assert_eq!(&frame[offset..offset + 4], &expected, "frame ({x},{y})");
        let shown = canvas
            .get_pixel(
                (rect.left() + rect.width() * (x as f32 + 0.5) / 96.0) as u32,
                (rect.top() + rect.height() * (y as f32 + 0.5) / 48.0) as u32,
            )
            .0;
        assert!(
            shown
                .into_iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 2),
            "canvas ({x},{y}): {shown:?}"
        );
    }
    assert_eq!(app(h).doc.editor.undo_id(), history);
}

#[test]
fn svg_root_absolute_units_import_paint_reset_undo_reopen_and_frame_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("root-absolute-size.svg");
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="2.54cm" height="3pc" viewBox="10 20 24 12" preserveAspectRatio="xMaxYMax slice"><rect x="12" y="22" width="12" height="8" fill="red"/><rect x="20" y="22" width="12" height="8" fill="blue"/></svg>"#;
    std::fs::write(&source, svg).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    settle(&mut h);
    app(&mut h)
        .edit("Set generated root-unit canvas", |project| {
            project.settings.canvas = [96, 48];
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
    assert_eq!(original.viewport, [96, 48]);
    assert_eq!(original.shapes.len(), 2);
    assert_eq!(
        original.shapes[0].transform,
        [4.0, 0.0, 0.0, 4.0, -40.0, -80.0]
    );
    let numeric = std::str::from_utf8(svg)
        .unwrap()
        .replace("2.54cm", "96")
        .replace("3pc", "48");
    assert_eq!(
        original,
        ct_draw::svg_import::parse_svg("root-absolute-size", numeric.as_bytes()).unwrap()
    );
    assert_eq!(app(&mut h).state.selection, vec![id]);
    assert!(app(&mut h).root_project().media.is_empty());
    let imported = app(&mut h).root_project().clone();
    let clip = imported.timeline.clip(id).unwrap();
    assert_eq!(clip.start, start);
    assert_eq!(clip.duration, Time::from_millis(5000));
    assert_eq!(clip.source_in, Time::ZERO);
    assert_eq!(clip.source_len, None);
    assert_eq!(imported.required_version(), 21);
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
    let label = ct_i18n::tr!("svg-paint-fill", number = 1_i64);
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
        .expect("actual root-unit SVG red paint channel")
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
    expected.shapes[0]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = Some([128, 0, 0, 255]);
    assert_eq!(artwork(&mut h, id), expected);
    let edited = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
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
    assert_eq!(app(&mut h).root_project(), &edited);
    assert_eq!(std::fs::read(&source).unwrap(), svg);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    let saved = directory.path().join("embedded-root-absolute-units.ctproj");
    app(&mut h).doc.save_as(&saved).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(&saved).unwrap()).unwrap()["version"],
        21
    );
    std::fs::remove_file(&source).unwrap();
    app(&mut h).doc = ct_app::document::Document::open(&saved).unwrap();
    assert_eq!(app(&mut h).root_project(), &edited);
    assert_eq!(artwork(&mut h, id), expected);
    pixels(&mut h, at, 128);
}
