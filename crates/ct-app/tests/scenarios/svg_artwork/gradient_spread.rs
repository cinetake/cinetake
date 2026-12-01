//! Imported authored periods retain their mode through ordinary paint/history/save.
use super::*;
use ct_model::svg::SvgGradientSpread;

fn pixels(h: &mut Harness<'static, Option<EditorApp>>, mode: SvgGradientSpread, red: u8) {
    app(h).set_selection(Vec::new());
    let at = Time::from_millis(500);
    app(h).state.playhead = at;
    settle(h);
    let history = app(h).doc.editor.undo_id();
    let frame = ct_engine::export::render_frame(app(h).root_project(), at, [96, 48], None).unwrap();
    let shown = h.render().unwrap();
    let rect = app(h).state.canvas.last_view;
    // Literal source axis24..40; fixed pixel centers cover periods before/after it.
    // Bounds are fixed before execution:2 frame RGB levels and3 scaled-canvas levels.
    for x in [4usize, 12, 20, 28, 36, 44, 52, 60, 68, 76, 84, 92] {
        let t = (x as f64 + 0.5 - 24.0) / 16.0;
        let u = match mode {
            SvgGradientSpread::Pad => t.clamp(0.0, 1.0),
            SvgGradientSpread::Repeat => t.rem_euclid(1.0),
            SvgGradientSpread::Reflect => 1.0 - (t.rem_euclid(2.0) - 1.0).abs(),
        };
        let expected = [
            (f64::from(red) * (1.0 - u)).round() as u8,
            0,
            (255.0 * u).round() as u8,
            255,
        ];
        let offset = (24 * 96 + x) * 4;
        let actual = &frame[offset..offset + 4];
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2),
            "{mode:?} frame x={x}: {actual:?} versus {expected:?}"
        );
        let actual = shown
            .get_pixel(
                (rect.left() + rect.width() * (x as f32 + 0.5) / 96.0) as u32,
                (rect.top() + rect.height() * 24.5 / 48.0) as u32,
            )
            .0;
        assert!(
            actual
                .into_iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 3),
            "{mode:?} canvas x={x}: {actual:?} versus {expected:?}"
        );
    }
    assert_eq!(app(h).doc.editor.undo_id(), history);
}

#[test]
fn svg_repeat_reflect_import_stop_rgb_reset_undo_reopen_and_shared_pixels_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    for (keyword, mode) in [
        ("repeat", SvgGradientSpread::Repeat),
        ("reflect", SvgGradientSpread::Reflect),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join(format!("local-{keyword}.svg"));
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="48"><defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="24" y1="0" x2="40" y2="0" spreadMethod="{keyword}"><stop offset="0" stop-color="red"/><stop offset="1" stop-color="blue"/></linearGradient><rect id="tile" width="96" height="48" fill="url(#g)" stroke="url(#g)" stroke-width="2"/></defs><use href="#tile"/></svg>"##
        );
        std::fs::write(&source, &svg).unwrap();
        let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
        let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
        settle(&mut h);
        app(&mut h)
            .edit("Generated spread canvas", |project| {
                project.settings.canvas = [96, 48];
                project.settings.background = [0, 0, 0, 255];
                Ok(())
            })
            .unwrap();
        let before = app(&mut h).root_project().clone();
        let undo = app(&mut h).doc.editor.undo_id();
        let id = ct_app::svg_artwork::import_file(app(&mut h), &source).unwrap();
        settle(&mut h);
        let original = artwork(&mut h, id);
        assert!(original.uses_gradient_spread());
        assert_eq!(
            original.gradients.len(),
            2,
            "fill and stroke remain independently owned"
        );
        assert!(
            original
                .gradients
                .iter()
                .all(|gradient| gradient.spread() == mode)
        );
        let gradient = original.shapes[0].fill.unwrap().paint.gradient.unwrap();
        let imported = app(&mut h).root_project().clone();
        assert_eq!(imported.required_version(), 37);
        app(&mut h).state.run(Action::Undo);
        settle(&mut h);
        assert_eq!(app(&mut h).root_project(), &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
        app(&mut h).state.run(Action::Redo);
        settle(&mut h);
        assert_eq!(app(&mut h).root_project(), &imported);
        pixels(&mut h, mode, 255);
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
            .expect("actual stop red control")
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
        assert_eq!(
            artwork(&mut h, id),
            expected,
            "RGB edit preserves spread/stroke/endpoints"
        );
        let edited = app(&mut h).root_project().clone();
        app(&mut h).state.run(Action::Undo);
        settle(&mut h);
        assert_eq!(app(&mut h).root_project(), &imported);
        app(&mut h).state.run(Action::Redo);
        settle(&mut h);
        assert_eq!(app(&mut h).root_project(), &edited);
        pixels(&mut h, mode, 128);
        let saved = directory.path().join(format!("embedded-{keyword}.ctproj"));
        app(&mut h).doc.save_as(&saved).unwrap();
        let mut lower: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&saved).unwrap()).unwrap();
        assert_eq!(lower["version"], 37);
        lower["version"] = 36.into();
        assert!(
            ct_model::Project::from_json(&serde_json::to_string(&lower).unwrap(), None).is_err()
        );
        let reopened = ct_app::document::Document::open(&saved).unwrap();
        assert_eq!(reopened.root_project(), &edited);
        app(&mut h).doc = reopened;
        pixels(&mut h, mode, 128);
        app(&mut h).set_selection(vec![id]);
        settle(&mut h);
        let reset = format!("{}: {}", ct_i18n::tr("svg-reset-color"), label);
        h.get_by_role_and_label(Role::Button, &reset).scroll_to_me();
        settle(&mut h);
        h.get_by_role_and_label(Role::Button, &reset).click();
        settle(&mut h);
        assert_eq!(artwork(&mut h, id), original);
        pixels(&mut h, mode, 255);
        assert_eq!(std::fs::read(&source).unwrap(), svg.as_bytes());
        assert_eq!(
            std::fs::metadata(&source).unwrap().modified().unwrap(),
            modified
        );
    }
}
