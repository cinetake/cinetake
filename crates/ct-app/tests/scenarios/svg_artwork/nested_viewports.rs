//! Real generated visible-viewport import and existing embedded paint controls.
use super::*;

#[test]
fn svg_nested_visible_viewports_import_paint_undo_reopen_and_canvas_frame_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("nested-visible.svg");
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="48"><svg overflow="visible" x="10" y="8" width="20px" height="20" viewBox="0 0 10 10"><rect x="-2" width="14" height="10" fill="red"/><svg overflow="visible" x="12" y="4" width="4" height="4" viewBox="0 0 4 4"><rect x="-1" width="6" height="4" fill="blue"/></svg></svg><svg overflow="visible" x="50" y="6" width="20" height="30" viewBox="10 20 10 10" preserveAspectRatio="xMaxYMax meet"><rect x="10" y="20" width="10" height="10" fill="lime"/></svg></svg>"#;
    std::fs::write(&source, svg).unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    settle(&mut h);
    app(&mut h)
        .edit("Set generated nested viewport canvas", |project| {
            project.settings.canvas = [80, 48];
            project.settings.background = [0, 0, 0, 255];
            Ok(())
        })
        .unwrap();
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let id = ct_app::svg_artwork::import_file(app(&mut h), &source).unwrap();
    settle(&mut h);
    assert_eq!(app(&mut h).state.selection, vec![id]);
    assert!(app(&mut h).root_project().media.is_empty());
    let original = artwork(&mut h, id);
    assert_eq!(original.shapes.len(), 3);
    assert_eq!(
        original.shapes[0].transform,
        [2.0, 0.0, 0.0, 2.0, 10.0, 8.0]
    );
    assert_eq!(
        original.shapes[1].transform,
        [2.0, 0.0, 0.0, 2.0, 34.0, 16.0]
    );
    assert_eq!(
        original.shapes[2].transform,
        [2.0, 0.0, 0.0, 2.0, 30.0, -24.0]
    );
    let imported = app(&mut h).root_project().clone();
    assert_eq!(
        imported.required_version(),
        21,
        "viewports flatten to ordinary embedded shapes"
    );
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);

    fn pixels(h: &mut Harness<'static, Option<EditorApp>>, red: u8) {
        let history = app(h).doc.editor.undo_id();
        app(h).set_selection(Vec::new());
        let at = Time::from_millis(500);
        app(h).state.playhead = at;
        settle(h);
        let frame =
            ct_engine::export::render_frame(app(h).root_project(), at, [80, 48], None).unwrap();
        let rect = app(h).state.canvas.last_view;
        let canvas = h.render().unwrap();
        // Red extends left of the first viewport; blue extends right of both
        // containing viewports. YMax meet puts green at 16..36, not 6..26.
        for (x, y, expected) in [
            (8, 12, [red, 0, 0, 255]),
            (20, 20, [red, 0, 0, 255]),
            (36, 20, [0, 0, 255, 255]),
            (42, 20, [0, 0, 255, 255]),
            (48, 20, [0, 0, 0, 255]),
            (55, 33, [0, 255, 0, 255]),
            (55, 10, [0, 0, 0, 255]),
            (0, 0, [0, 0, 0, 255]),
        ] {
            let offset = (y * 80 + x) * 4;
            assert_eq!(&frame[offset..offset + 4], &expected, "frame ({x},{y})");
            let shown = canvas
                .get_pixel(
                    (rect.left() + rect.width() * (x as f32 + 0.5) / 80.0) as u32,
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
    pixels(&mut h, 255);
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
        .expect("actual nested SVG red paint channel")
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
    pixels(&mut h, 128);
    assert_eq!(std::fs::read(&source).unwrap(), svg);
    let saved = directory.path().join("embedded-nested.ctproj");
    app(&mut h).doc.save_as(&saved).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(&saved).unwrap()).unwrap()["version"],
        21
    );
    std::fs::remove_file(&source).unwrap();
    app(&mut h).doc = ct_app::document::Document::open(&saved).unwrap();
    assert_eq!(app(&mut h).root_project(), &edited);
    assert_eq!(artwork(&mut h, id), expected);
    pixels(&mut h, 128);

    let rejected = directory.path().join("clipped.svg");
    std::fs::write(&rejected, br#"<svg width="80" height="48"><svg x="10" y="8" width="20" height="20"><rect width="40" height="40"/></svg></svg>"#).unwrap();
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    assert!(ct_app::svg_artwork::import_file(app(&mut h), &rejected).is_none());
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
}
