//! Normal import, independent opaque stop controls and shared frame/canvas output.
use super::*;

fn pixels(h: &mut Harness<'static, Option<EditorApp>>, red: u8) {
    let history = app(h).doc.editor.undo_id();
    app(h).set_selection(Vec::new());
    let at = Time::from_millis(500);
    app(h).state.playhead = at;
    settle(h);
    let frame = ct_engine::export::render_frame(app(h).root_project(), at, [96, 48], None).unwrap();
    let rect = app(h).state.canvas.last_view;
    let canvas = h.render().unwrap();
    // Deliberately sample the literal pad colors, not interpolation rounding.
    for (x, y, expected) in [
        (8, 12, [red, 0, 0, 255]),
        (36, 12, [0, 0, 255, 255]),
        (56, 36, [255, 0, 0, 255]),
        (84, 36, [0, 0, 255, 255]),
        (46, 24, [0, 0, 0, 255]),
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
fn svg_linear_gradient_stop_import_rgb_reset_history_reopen_and_pixels_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("independent-gradients.svg");
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="48"><defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="14" y1="0" x2="26" y2="0" spreadMethod="pad"><stop offset="0" stop-color="red"/><stop offset="1" stop-color="blue"/></linearGradient><rect id="tile" width="36" height="16" fill="url(#g)" stroke="url(#g)" stroke-width="2"/></defs><use href="#tile" x="4" y="4"/><use href="#tile" x="52" y="28"/></svg>"##;
    std::fs::write(&source, svg).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    settle(&mut h);
    app(&mut h)
        .edit("Set generated gradient canvas", |project| {
            project.settings.canvas = [96, 48];
            project.settings.background = [0, 0, 0, 255];
            Ok(())
        })
        .unwrap();
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let id = ct_app::svg_artwork::import_file(app(&mut h), &source).unwrap();
    settle(&mut h);
    let original = artwork(&mut h, id);
    assert_eq!(original.shapes.len(), 2);
    assert_eq!(original.gradients.len(), 4);
    let gradient = original.shapes[0].fill.unwrap().paint.gradient.unwrap();
    let references: std::collections::HashSet<_> = original
        .shapes
        .iter()
        .flat_map(|shape| {
            [
                shape.fill.unwrap().paint.gradient.unwrap(),
                shape.stroke.unwrap().paint.gradient.unwrap(),
            ]
        })
        .collect();
    assert_eq!(
        references.len(),
        4,
        "each fill, stroke and use owns its stop overrides"
    );
    let just_imported = app(&mut h).root_project().clone();
    assert_eq!(just_imported.required_version(), 36);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &just_imported);
    // A second clip deliberately shares the immutable source allocation. Editing
    // the first uses Arc::make_mut and must leave this clip exactly unchanged.
    let source_arc = app(&mut h)
        .project()
        .timeline
        .clip(id)
        .unwrap()
        .source
        .clone();
    let other = app(&mut h)
        .edit("Add generated shared SVG control", |project| {
            project.timeline.insert_clip(
                0,
                ct_model::Clip::new(
                    Time::from_millis(6000),
                    Time::from_millis(5000),
                    source_arc,
                    Time::ZERO,
                    None,
                ),
            )
        })
        .unwrap();
    let imported = app(&mut h).root_project().clone();
    let other_before = imported.timeline.clip(other).unwrap().clone();
    pixels(&mut h, 255);
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    let paint = ct_i18n::tr!("svg-paint-fill", number = 1_i64);
    let label = ct_i18n::tr!("svg-gradient-stop", paint = paint.clone(), number = 1_i64);
    assert!(
        h.query_by_role_and_label(Role::ColorWell, &paint).is_none(),
        "gradient paint must not expose a whole-solid color control"
    );
    h.get_by_role_and_label(Role::ColorWell, &label)
        .scroll_to_me();
    settle(&mut h);
    let idle_history = app(&mut h).doc.editor.undo_id();
    h.get_by_role_and_label(Role::ColorWell, &label).click();
    settle(&mut h);
    assert!(
        !h.query_all_by_role(Role::SpinButton).any(|node| node
            .accesskit_node()
            .value()
            .is_some_and(|value| value.starts_with("A "))),
        "RGB-only stop picker"
    );
    h.key_press(egui::Key::Escape);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
    assert_eq!(app(&mut h).doc.editor.undo_id(), idle_history);

    h.get_by_role_and_label(Role::ColorWell, &label).click();
    settle(&mut h);
    app(&mut h).settings.show_properties = false;
    settle(&mut h);
    app(&mut h).settings.show_properties = true;
    settle(&mut h);
    assert!(
        !h.query_all_by_role(Role::SpinButton).any(|node| node
            .accesskit_node()
            .value()
            .is_some_and(|value| value.starts_with("R "))),
        "hidden Properties retires the popup"
    );
    assert_eq!(app(&mut h).root_project(), &imported);
    assert_eq!(app(&mut h).doc.editor.undo_id(), idle_history);
    h.get_by_role_and_label(Role::ColorWell, &label).click();
    settle(&mut h);
    // An observed A -> empty -> A transition must retire the old popup even if
    // the model, source Arc and selected public ClipId return to their old values.
    app(&mut h).set_selection(Vec::new());
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    assert!(!h.query_all_by_role(Role::SpinButton).any(|node| {
        node.accesskit_node()
            .value()
            .is_some_and(|value| value.starts_with("R "))
    }));
    assert_eq!(app(&mut h).root_project(), &imported);
    assert_eq!(app(&mut h).doc.editor.undo_id(), idle_history);
    h.get_by_role_and_label(Role::ColorWell, &label).click();
    settle(&mut h);
    h.query_all_by_role(Role::SpinButton)
        .find(|node| {
            node.accesskit_node()
                .value()
                .is_some_and(|value| value.starts_with("R "))
        })
        .expect("actual opaque stop red channel")
        .click();
    settle(&mut h);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text("128".into()));
    h.key_press(egui::Key::Enter);
    settle(&mut h);
    h.key_press(egui::Key::Escape);
    settle(&mut h);
    let mut expected = original.clone();
    expected.gradients[gradient].stops_mut()[0].override_color = Some([128, 0, 0, 255]);
    assert_eq!(artwork(&mut h, id), expected);
    assert_eq!(
        app(&mut h).project().timeline.clip(other).unwrap(),
        &other_before
    );
    let edited = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(
        app(&mut h).root_project(),
        &imported,
        "one color interaction is one Undo"
    );
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    pixels(&mut h, 128);
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    let reset = format!("{}: {}", ct_i18n::tr("svg-reset-color"), label);
    h.get_by_role_and_label(Role::Button, &reset).scroll_to_me();
    settle(&mut h);
    h.get_by_role_and_label(Role::Button, &reset).click();
    settle(&mut h);
    assert_eq!(artwork(&mut h, id), original);
    assert_eq!(
        app(&mut h).project().timeline.clip(other).unwrap(),
        &other_before
    );
    pixels(&mut h, 255);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    assert_eq!(std::fs::read(&source).unwrap(), svg);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    let saved = directory.path().join("embedded-gradient.ctproj");
    app(&mut h).doc.save_as(&saved).unwrap();
    let mut lower: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&saved).unwrap()).unwrap();
    assert_eq!(lower["version"], 36);
    lower["version"] = 35.into();
    assert!(ct_model::Project::from_json(&serde_json::to_string(&lower).unwrap(), None).is_err());
    std::fs::remove_file(&source).unwrap();
    app(&mut h).doc = ct_app::document::Document::open(&saved).unwrap();
    assert_eq!(app(&mut h).root_project(), &edited);
    assert_eq!(artwork(&mut h, id), expected);
    pixels(&mut h, 128);
    app(&mut h).set_selection(vec![id]);
    app(&mut h)
        .edit("Lock generated gradient track", |project| {
            let at = project.timeline.find(id).unwrap();
            project.timeline.tracks[at.track].locked = true;
            Ok(())
        })
        .unwrap();
    settle(&mut h);
    assert!(
        h.get_by_role_and_label(Role::ColorWell, &label)
            .accesskit_node()
            .is_disabled()
    );
}
