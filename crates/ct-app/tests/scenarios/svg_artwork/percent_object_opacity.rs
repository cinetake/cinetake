//! One real percentage-opacity import/edit/reset/history/embedded pixel route.
use super::*;

fn pixels(h: &mut Harness<'static, Option<EditorApp>>, at: Time, red: u8) {
    let history = app(h).doc.editor.undo_id();
    app(h).set_selection(Vec::new());
    app(h).state.playhead = at;
    settle(h);
    let frame = ct_engine::export::render_frame(app(h).root_project(), at, [40, 16], None).unwrap();
    let rect = app(h).state.canvas.last_view;
    let canvas = h.render().unwrap();
    for (x, expected) in [
        (6, [red, 0, 0, 255]),
        (12, [0, 0, 128, 255]),
        (18, [0, 0, 128, 255]),
        (24, [64, 0, 0, 255]),
        (27, [0, 64, 0, 255]),
        (36, [191, 191, 0, 255]),
    ] {
        let offset = (8 * 40 + x) * 4;
        assert!(
            frame[offset..offset + 4]
                .iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 1),
            "frame x={x}: {:?}",
            &frame[offset..offset + 4],
        );
        let shown = canvas
            .get_pixel(
                (rect.left() + rect.width() * x as f32 / 40.0) as u32,
                (rect.top() + rect.height() * 0.5) as u32,
            )
            .0;
        assert!(
            shown
                .into_iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 2),
            "canvas x={x}: {shown:?}",
        );
    }
    assert_eq!(app(h).doc.editor.undo_id(), history);
}

#[test]
fn svg_percentage_object_opacity_import_overlap_color_reset_undo_reopen_and_frame_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("percentage-opacity.svg");
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="16" opacity="100%"><defs><g id="tile"><rect width="4" height="4" fill="yellow"/></g></defs><g opacity="50%"><rect x="2" y="2" width="12" height="12" fill="red"/><rect x="10" y="2" width="12" height="12" fill="blue"/></g><rect x="24" y="4" width="6" height="8" fill="lime" stroke="red" stroke-width="2" style="opacity:25%"/><use href="#tile" x="34" y="6" opacity="75%"/></svg>"##;
    std::fs::write(&source, svg).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    settle(&mut h);
    app(&mut h)
        .edit("Set generated percentage-opacity canvas", |project| {
            project.settings.canvas = [40, 16];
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
    assert_eq!(original.shapes.len(), 4);
    assert_eq!(
        original
            .opacity_groups
            .iter()
            .map(|group| (group.first_shape, group.end_shape, group.opacity))
            .collect::<Vec<_>>(),
        vec![(0, 2, 0.5), (2, 3, 0.25), (3, 4, 0.75)],
    );
    let numeric = std::str::from_utf8(svg)
        .unwrap()
        .replace("100%", "1")
        .replace("50%", ".5")
        .replace("25%", ".25")
        .replace("75%", ".75");
    assert_eq!(
        original,
        ct_draw::svg_import::parse_svg("percentage-opacity", numeric.as_bytes()).unwrap()
    );
    assert_eq!(app(&mut h).state.selection, vec![id]);
    assert!(app(&mut h).root_project().media.is_empty());
    let imported = app(&mut h).root_project().clone();
    let clip = imported.timeline.clip(id).unwrap();
    assert_eq!(clip.start, start, "authored insertion ticks are unchanged");
    assert_eq!(clip.duration, Time::from_millis(5000));
    assert_eq!(clip.source_in, Time::ZERO);
    assert_eq!(clip.source_len, None);
    assert_eq!(imported.required_version(), 30);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
    let at = start + Time::from_millis(500);
    pixels(&mut h, at, 128);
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
        .expect("red channel in actual SVG paint popup")
        .click();
    settle(&mut h);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.event(egui::Event::Text("128".into()));
    h.key_press(Key::Enter);
    settle(&mut h);
    h.key_press(Key::Escape);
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
    pixels(&mut h, at, 64);
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    let reset = format!("{}: {}", ct_i18n::tr("svg-reset-color"), label);
    h.get_by_role_and_label(Role::Button, &reset).scroll_to_me();
    settle(&mut h);
    h.get_by_role_and_label(Role::Button, &reset).click();
    settle(&mut h);
    assert_eq!(artwork(&mut h, id), original);
    pixels(&mut h, at, 128);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    assert_eq!(std::fs::read(&source).unwrap(), svg);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    let saved = directory.path().join("embedded-percentage-opacity.ctproj");
    app(&mut h).doc.save_as(&saved).unwrap();
    std::fs::remove_file(&source).unwrap();
    app(&mut h).doc = ct_app::document::Document::open(&saved).unwrap();
    assert_eq!(app(&mut h).root_project(), &edited);
    assert_eq!(artwork(&mut h, id), expected);
    assert_eq!(app(&mut h).root_project().required_version(), 30);
    assert_eq!(
        app(&mut h).root_project().timeline.clip(id).unwrap().start,
        start
    );
    pixels(&mut h, at, 64);
}
