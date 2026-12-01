//! A local leaf clip follows ordinary reuse/placement and survives paint editing.
use super::*;

fn pixels(h: &mut Harness<'static, Option<EditorApp>>, red: u8) {
    app(h).set_selection(Vec::new());
    let at = Time::from_millis(500);
    app(h).state.playhead = at;
    settle(h);
    let history = app(h).doc.editor.undo_id();
    let frame = ct_engine::export::render_frame(app(h).root_project(), at, [64, 40], None).unwrap();
    let canvas = h.render().unwrap();
    let rect = app(h).state.canvas.last_view;
    // Literal geometry: use(8,6) plus leaf translate(4,2) puts the clip at
    // [12,12]..[28,28]. The width8 blue stroke survives on the left inside
    // the clip; right fill and top stroke are excluded. Interior probes avoid
    // mask/shape edges. Fixed bounds before execution:1 frame/2 canvas levels.
    for (x, y, expected) in [
        (14usize, 20usize, [0, 0, 255, 255]),
        (22, 20, [red, 0, 0, 255]),
        (32, 20, [0, 0, 0, 255]),
        (22, 9, [0, 0, 0, 255]),
    ] {
        let offset = (y * 64 + x) * 4;
        let actual = &frame[offset..offset + 4];
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            "rect-clip frame ({x},{y}): {actual:?} versus {expected:?}"
        );
        let shown = canvas
            .get_pixel(
                (rect.left() + rect.width() * (x as f32 + 0.5) / 64.0) as u32,
                (rect.top() + rect.height() * (y as f32 + 0.5) / 40.0) as u32,
            )
            .0;
        assert!(
            shown
                .into_iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 2),
            "rect-clip canvas ({x},{y}): {shown:?} versus {expected:?}"
        );
    }
    assert_eq!(app(h).doc.editor.undo_id(), history);
}

#[test]
fn svg_rect_clip_local_use_import_paint_reset_undo_reopen_and_shared_pixels_scenario() {
    run_rect_clip_scenario(br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="40"><defs><clipPath id="crop" clipPathUnits="userSpaceOnUse"><rect x="0" y="4" width="16" height="16"/></clipPath><rect id="tile" width="32" height="24" fill="red" stroke="blue" stroke-width="8" transform="translate(4 2)" clip-path="url(#crop)"/></defs><use href="#tile" x="8" y="6"/></svg>"##);
}

#[test]
fn svg_rect_clip_axis_transform_import_paint_reset_undo_reopen_and_shared_pixels_scenario() {
    // The clip maps x0..8 through16-2x, and y0..8 through4+2y: same
    // literal local rectangle[0,4,16,16], before existing leaf/use placement.
    run_rect_clip_scenario(br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="40"><defs><clipPath id="crop" clipPathUnits="userSpaceOnUse" transform="translate(16 4) scale(-2 2)"><rect x="0" y="0" width="8" height="8"/></clipPath><rect id="tile" width="32" height="24" fill="red" stroke="blue" stroke-width="8" transform="translate(4 2)" clip-path="url(#crop)"/></defs><use href="#tile" x="8" y="6"/></svg>"##);
}

#[test]
fn svg_rect_clip_child_transform_import_paint_reset_undo_reopen_and_shared_pixels_scenario() {
    // Parent translation(8,0) after child translation(8,4) and scale(-2,2)
    // maps [0,0]..[8,8] to the unchanged local [0,4]..[16,20] rectangle.
    run_rect_clip_scenario(br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="40"><defs><clipPath id="crop" clipPathUnits="userSpaceOnUse" transform="translate(8 0)"><rect x="0" y="0" width="8" height="8" transform="translate(8 4) scale(-2 2)"/></clipPath><rect id="tile" width="32" height="24" fill="red" stroke="blue" stroke-width="8" transform="translate(4 2)" clip-path="url(#crop)"/></defs><use href="#tile" x="8" y="6"/></svg>"##);
}

#[test]
fn svg_rect_clip_quarter_turn_child_import_paint_reset_undo_reopen_and_shared_pixels_scenario() {
    // The exact child matrix maps x0..16/y4..20 through x'=20-y,y'=x+4:
    // local bounds stay [0,4]..[16,20]. Existing use/leaf placement therefore
    // retains all literal mask/fill/stroke pixels and the same paint/Undo flow.
    run_rect_clip_scenario(br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="40"><defs><clipPath id="crop" clipPathUnits="userSpaceOnUse"><rect x="0" y="4" width="16" height="16" transform="matrix(0 1 -1 0 20 4)"/></clipPath><rect id="tile" width="32" height="24" fill="red" stroke="blue" stroke-width="8" transform="translate(4 2)" clip-path="url(#crop)"/></defs><use href="#tile" x="8" y="6"/></svg>"##);
}

fn run_rect_clip_scenario(svg: &[u8]) {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("local-rect-clip.svg");
    std::fs::write(&source, svg).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 900.0));
    settle(&mut h);
    app(&mut h)
        .edit("Generated rectangular-clip canvas", |project| {
            project.settings.canvas = [64, 40];
            project.settings.background = [0, 0, 0, 255];
            Ok(())
        })
        .unwrap();
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let id = ct_app::svg_artwork::import_file(app(&mut h), &source).unwrap();
    settle(&mut h);
    let original = artwork(&mut h, id);
    assert_eq!(original.viewport, [64, 40]);
    assert_eq!(original.shapes.len(), 1, "definitions do not paint");
    assert_eq!(original.clip_rects.len(), 1);
    assert_eq!(original.clip_rects[0].shape, 0);
    assert_eq!(original.clip_rects[0].rect, [0.0, 4.0, 16.0, 16.0]);
    assert_eq!(
        original.shapes[0].transform,
        [1.0, 0.0, 0.0, 1.0, 12.0, 8.0]
    );
    assert_eq!(
        original.shapes[0].fill.unwrap().paint.original,
        [255, 0, 0, 255]
    );
    assert_eq!(
        original.shapes[0].stroke.unwrap().paint.original,
        [0, 0, 255, 255]
    );
    assert!(app(&mut h).root_project().media.is_empty());
    let imported = app(&mut h).root_project().clone();
    assert_eq!(imported.required_version(), 42);
    let import_history = app(&mut h).doc.editor.undo_id();
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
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
        .expect("actual clipped fill red channel")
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
    assert_eq!(
        artwork(&mut h, id),
        expected,
        "paint keeps the clip and placement"
    );
    let edited = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
    assert_eq!(app(&mut h).doc.editor.undo_id(), import_history);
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
    pixels(&mut h, 255);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    let saved = directory.path().join("embedded-rect-clip.ctproj");
    app(&mut h).doc.save_as(&saved).unwrap();
    let mut lower: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&saved).unwrap()).unwrap();
    assert_eq!(lower["version"], 42);
    lower["version"] = 41.into();
    assert!(ct_model::Project::from_json(&serde_json::to_string(&lower).unwrap(), None).is_err());
    assert_eq!(std::fs::read(&source).unwrap(), svg);
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
    std::fs::remove_file(&source).unwrap();
    app(&mut h).doc = ct_app::document::Document::open(&saved).unwrap();
    assert_eq!(app(&mut h).root_project(), &edited);
    assert_eq!(artwork(&mut h, id), expected);
    pixels(&mut h, 128);
}
