//! Explicit generated SVG import, real paint control, history and embedded persistence.
use super::*;
use ct_model::{ClipSource, Time};
use egui::accesskit::Role;

#[path = "svg_artwork/nested_viewports.rs"]
mod nested_viewports;

#[path = "svg_artwork/percent_object_opacity.rs"]
mod percent_object_opacity;

#[path = "svg_artwork/root_absolute_units.rs"]
mod root_absolute_units;

#[test]
fn svg_static_opacity_import_paint_history_reopen_and_pixels_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("static-opacity.svg");
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="16"><g opacity=".5"><rect x="2" y="2" width="12" height="12" fill="red"/><rect x="10" y="2" width="12" height="12" fill="blue"/></g><rect x="24" y="4" width="6" height="8" fill="lime" stroke="red" stroke-width="2" opacity=".5"/></svg>"#;
    std::fs::write(&source, svg).unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    settle(&mut h);
    app(&mut h)
        .edit("Set generated opacity canvas", |project| {
            project.settings.canvas = [32, 16];
            project.settings.background = [0, 0, 0, 255];
            Ok(())
        })
        .unwrap();
    let before = app(&mut h).root_project().clone();
    let before_history = app(&mut h).doc.editor.undo_id();
    let id = ct_app::svg_artwork::import_file(app(&mut h), &source).unwrap();
    settle(&mut h);
    let original = artwork(&mut h, id);
    assert_eq!(
        original.opacity_groups,
        vec![
            ct_model::svg::SvgOpacityGroup {
                first_shape: 0,
                end_shape: 2,
                opacity: 0.5
            },
            ct_model::svg::SvgOpacityGroup {
                first_shape: 2,
                end_shape: 3,
                opacity: 0.5
            },
        ]
    );
    assert_eq!(app(&mut h).state.selection, vec![id]);
    assert!(app(&mut h).root_project().media.is_empty());
    let imported = app(&mut h).root_project().clone();
    assert_eq!(imported.required_version(), 30);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), before_history);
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
            ct_engine::export::render_frame(app(h).root_project(), at, [32, 16], None).unwrap();
        let rect = app(h).state.canvas.last_view;
        let canvas = h.render().unwrap();
        // Overlap stays blue: group alpha is applied after the red/blue children,
        // and the geometry stroke is composited with its fill before object alpha.
        for (x, expected) in [
            (6, [red, 0, 0, 255]),
            (12, [0, 0, 128, 255]),
            (18, [0, 0, 128, 255]),
            (24, [128, 0, 0, 255]),
            (27, [0, 128, 0, 255]),
        ] {
            let offset = (8 * 32 + x) * 4;
            assert!(
                frame[offset..offset + 4]
                    .iter()
                    .zip(expected)
                    .all(|(a, b)| a.abs_diff(b) <= 1),
                "frame x={x}: {:?}",
                &frame[offset..offset + 4]
            );
            let shown = canvas
                .get_pixel(
                    (rect.left() + rect.width() * x as f32 / 32.0) as u32,
                    (rect.top() + rect.height() * 0.5) as u32,
                )
                .0;
            assert!(
                shown
                    .into_iter()
                    .zip(expected)
                    .all(|(a, b)| a.abs_diff(b) <= 2),
                "canvas x={x}: {shown:?}"
            );
        }
        assert_eq!(app(h).doc.editor.undo_id(), history);
    }
    pixels(&mut h, 128);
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
        .expect("red channel in real SVG paint popup")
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
    pixels(&mut h, 64);
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    let reset = format!("{}: {}", ct_i18n::tr("svg-reset-color"), label);
    h.get_by_role_and_label(Role::Button, &reset).scroll_to_me();
    settle(&mut h);
    h.get_by_role_and_label(Role::Button, &reset).click();
    settle(&mut h);
    assert_eq!(artwork(&mut h, id), original);
    pixels(&mut h, 128);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    assert_eq!(std::fs::read(&source).unwrap(), svg);
    let path = directory.path().join("embedded-opacity.ctproj");
    app(&mut h).doc.save_as(&path).unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(&path).unwrap()).unwrap()["version"],
        30
    );
    std::fs::remove_file(&source).unwrap();
    app(&mut h).doc = ct_app::document::Document::open(&path).unwrap();
    assert_eq!(app(&mut h).root_project(), &edited);
    assert_eq!(artwork(&mut h, id), expected);
    pixels(&mut h, 64);
}

fn settle(h: &mut Harness<'static, Option<EditorApp>>) {
    h.run_steps(3);
    h.run_idle();
}

fn artwork(
    h: &mut Harness<'static, Option<EditorApp>>,
    id: ct_model::ClipId,
) -> ct_model::svg::SvgArtwork {
    let ClipSource::Svg(artwork) = &app(h).project().timeline.clip(id).unwrap().source else {
        panic!("expected embedded SVG");
    };
    artwork.as_ref().clone()
}

pub fn flow() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("owned-vector.svg");
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="48" viewBox="0 0 64 48"><rect x="2" y="2" width="25" height="40" fill="#115588" stroke="#224466"/><rect x="33" y="2" width="25" height="40" fill="#115588"/></svg>"##;
    std::fs::write(&source, svg).unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    settle(&mut h);
    let before = app(&mut h).root_project().clone();
    let id = ct_app::svg_artwork::import_file(app(&mut h), &source).unwrap();
    settle(&mut h);
    assert_eq!(app(&mut h).state.selection, vec![id]);
    assert!(app(&mut h).root_project().media.is_empty());
    let imported = app(&mut h).root_project().clone();
    let original = artwork(&mut h, id);
    assert_eq!(original.name, "owned-vector");
    assert_eq!(original.shapes.len(), 2);
    let undo = app(&mut h).doc.editor.undo_id();
    assert!(undo.is_some());
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &before);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);

    let label = ct_i18n::tr!("svg-paint-fill", number = 1_i64);
    h.get_by_role_and_label(Role::ColorWell, &label)
        .scroll_to_me();
    settle(&mut h);
    h.get_by_role_and_label(Role::ColorWell, &label).click();
    settle(&mut h);
    h.key_press(egui::Key::Escape);
    settle(&mut h);
    assert_eq!(artwork(&mut h, id), original);
    assert_eq!(
        app(&mut h).doc.editor.undo_id(),
        undo,
        "opening the picker is a true no-op"
    );

    h.get_by_role_and_label(Role::ColorWell, &label).click();
    settle(&mut h);
    // The existing egui byte-color editor exposes prefixed R/G/B/A values.
    h.query_all_by_role(Role::SpinButton)
        .find(|node| {
            node.accesskit_node()
                .value()
                .is_some_and(|value| value.starts_with("R "))
        })
        .expect("red channel in the real color popup")
        .click();
    settle(&mut h);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text("200".into()));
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
        .override_color = Some([200, 85, 136, 255]);
    assert_eq!(
        artwork(&mut h, id),
        expected,
        "only the selected fill changes, not equal-colored neighbors or stroke"
    );
    let edited = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(
        app(&mut h).root_project(),
        &imported,
        "one color gesture is one Undo"
    );
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    let reset = format!("{}: {}", ct_i18n::tr("svg-reset-color"), label);
    h.get_by_role_and_label(Role::Button, &reset).scroll_to_me();
    settle(&mut h);
    h.get_by_role_and_label(Role::Button, &reset).click();
    settle(&mut h);
    assert_eq!(artwork(&mut h, id), original);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    assert_eq!(std::fs::read(&source).unwrap(), svg);

    let path = directory.path().join("embedded.ctproj");
    app(&mut h).doc.save_as(&path).unwrap();
    std::fs::remove_file(&source).unwrap();
    let reopened = ct_app::document::Document::open(&path).unwrap();
    assert_eq!(
        reopened.root_project(),
        &edited,
        "embedded geometry survives removal of the original file"
    );
    app(&mut h).doc = reopened;
    app(&mut h).set_selection(vec![id]);
    app(&mut h)
        .edit("Lock SVG track", |project| {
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
    let unsupported = directory.path().join("unsupported.svg");
    std::fs::write(&unsupported, br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><image href="file:///unapproved.png" width="10" height="10"/></svg>"#).unwrap();
    let protected = app(&mut h).root_project().clone();
    let protected_history = app(&mut h).doc.editor.undo_id();
    assert!(ct_app::svg_artwork::import_file(app(&mut h), &unsupported).is_none());
    assert_eq!(app(&mut h).root_project(), &protected);
    assert_eq!(app(&mut h).doc.editor.undo_id(), protected_history);
    assert!(
        app(&mut h)
            .state
            .notice
            .as_ref()
            .is_some_and(|notice| notice.is_error)
    );
    drop(h);
    directory.close().unwrap();
}

#[test]
fn svg_elliptical_arc_import_and_frame_export_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("arc.svg");
    std::fs::write(
        &source,
        br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="48"><path fill="#ff0000" d="M12 30 A20 20 0 0 1 52 30 Z"/></svg>"##,
    )
    .unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    settle(&mut h);
    app(&mut h)
        .edit("Set arc fixture canvas", |project| {
            project.settings.canvas = [64, 48];
            project.settings.background = [0; 4];
            Ok(())
        })
        .unwrap();
    let before = app(&mut h).root_project().clone();
    let id = ct_app::svg_artwork::import_file(app(&mut h), &source).unwrap();
    settle(&mut h);
    assert_eq!(app(&mut h).state.selection, vec![id]);
    assert!(
        artwork(&mut h, id).shapes[0]
            .path
            .iter()
            .any(|segment| matches!(segment, ct_model::svg::SvgCommand::Cubic(..)))
    );
    let imported = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &before);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);

    let path = directory.path().join("embedded-arc.ctproj");
    app(&mut h).doc.save_as(&path).unwrap();
    std::fs::remove_file(&source).unwrap();
    let reopened = ct_app::document::Document::open(&path).unwrap();
    assert_eq!(reopened.root_project(), &imported);
    let pixels = ct_engine::export::render_frame(
        reopened.root_project(),
        Time::from_millis(500),
        [64, 48],
        None,
    )
    .unwrap();
    // At y=18 the upper half-ellipse includes its center, but not the upper corners.
    for (x, y, expected) in [
        (32, 18, [255, 0, 0, 255]),
        (13, 18, [0; 4]),
        (32, 34, [0; 4]),
    ] {
        let at = (y * 64 + x) * 4;
        assert_eq!(&pixels[at..at + 4], &expected, "pixel ({x}, {y})");
    }
}

#[test]
fn svg_local_use_import_history_and_embedded_frame_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("local-symbols.svg");
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="48"><defs><g id="part" transform="translate(1 0)"><rect width="16" height="20"/></g><rect id="unused" width="80" height="48" fill="green"/></defs><use href="#part" x="4" y="6" fill="red" transform="translate(2 0)"/><use href="#part" x="30" y="6" fill="blue" transform="scale(1.5 1)"/></svg>"##;
    std::fs::write(&source, svg).unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    settle(&mut h);
    app(&mut h)
        .edit("Set generated local SVG canvas", |project| {
            project.settings.canvas = [80, 48];
            project.settings.background = [0; 4];
            Ok(())
        })
        .unwrap();
    let before = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    let id = ct_app::svg_artwork::import_file(app(&mut h), &source).unwrap();
    settle(&mut h);
    assert_eq!(app(&mut h).state.selection, vec![id]);
    let embedded = artwork(&mut h, id);
    assert_eq!(
        embedded.shapes.len(),
        2,
        "definitions do not paint by themselves"
    );
    assert_ne!(embedded.shapes[0].fill, embedded.shapes[1].fill);
    let imported = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
    assert_eq!(std::fs::read(&source).unwrap(), svg);

    let path = directory.path().join("embedded-local-use.ctproj");
    app(&mut h).doc.save_as(&path).unwrap();
    std::fs::remove_file(&source).unwrap();
    let reopened = ct_app::document::Document::open(&path).unwrap();
    assert_eq!(reopened.root_project(), &imported);
    let pixels = ct_engine::export::render_frame(
        reopened.root_project(),
        Time::from_millis(500),
        [80, 48],
        None,
    )
    .unwrap();
    // Parent * use transform * x/y translation * target transform.
    // The red rectangle starts at (7, 6); blue starts at (46.5, 6).
    for (x, y, expected) in [
        (10, 10, [255, 0, 0, 255]),
        (50, 10, [0, 0, 255, 255]),
        (4, 10, [0; 4]),
        (35, 10, [0; 4]),
        (0, 0, [0; 4]),
    ] {
        let at = (y * 80 + x) * 4;
        assert_eq!(&pixels[at..at + 4], &expected, "pixel ({x}, {y})");
    }
}

#[test]
fn svg_viewbox_meet_and_slice_import_history_and_frame_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    for (name, policy, samples) in [
        (
            "right-fit",
            "xMaxYMin meet",
            vec![
                (5, 20, [0; 4]),
                (45, 5, [255, 0, 0, 255]),
                (45, 15, [0, 0, 255, 255]),
                (65, 30, [0, 255, 0, 255]),
            ],
        ),
        (
            "bottom-slice",
            "xMinYMax slice",
            vec![
                (5, 5, [0, 255, 0, 255]),
                (45, 15, [0, 255, 0, 255]),
                (75, 35, [0, 255, 0, 255]),
            ],
        ),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join(format!("{name}.svg"));
        let svg = format!(
            r##"<svg width="80" height="40" viewBox="10 20 20 20" preserveAspectRatio="{policy}"><rect x="10" y="20" width="20" height="5" fill="#ff0000"/><rect x="10" y="25" width="20" height="5" fill="#0000ff"/><rect x="10" y="30" width="20" height="10" fill="#00ff00"/></svg>"##
        );
        std::fs::write(&source, &svg).unwrap();
        let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
        settle(&mut h);
        app(&mut h)
            .edit("Set generated SVG viewport canvas", |project| {
                project.settings.canvas = [80, 40];
                project.settings.background = [0; 4];
                Ok(())
            })
            .unwrap();
        let before = app(&mut h).root_project().clone();
        let history = app(&mut h).doc.editor.undo_id();
        let id = ct_app::svg_artwork::import_file(app(&mut h), &source).unwrap();
        settle(&mut h);
        assert_eq!(app(&mut h).state.selection, vec![id]);
        assert_eq!(artwork(&mut h, id).viewport, [80, 40]);
        let imported = app(&mut h).root_project().clone();
        assert_eq!(imported.required_version(), 21);
        app(&mut h).state.run(Action::Undo);
        settle(&mut h);
        assert_eq!(app(&mut h).root_project(), &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), history);
        app(&mut h).state.run(Action::Redo);
        settle(&mut h);
        assert_eq!(app(&mut h).root_project(), &imported);
        assert_eq!(std::fs::read(&source).unwrap(), svg.as_bytes());
        let path = directory.path().join("embedded-viewport.ctproj");
        app(&mut h).doc.save_as(&path).unwrap();
        std::fs::remove_file(&source).unwrap();
        let reopened = ct_app::document::Document::open(&path).unwrap();
        assert_eq!(reopened.root_project(), &imported);
        let pixels = ct_engine::export::render_frame(
            reopened.root_project(),
            Time::from_millis(500),
            [80, 40],
            None,
        )
        .unwrap();
        for (x, y, expected) in samples {
            let at = (y * 80 + x) * 4;
            assert_eq!(&pixels[at..at + 4], &expected, "{name}: ({x}, {y})");
        }
    }
}

#[test]
fn svg_visible_symbol_import_paint_history_and_embedded_frame_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("visible-symbol.svg");
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="48"><defs><symbol id="tile" overflow="visible" width="20" height="20" viewBox="0 0 10 10"><rect x="-2" width="14" height="10"/></symbol></defs><use href="#tile" x="5" y="6" fill="red"/><use href="#tile" x="45" y="6" width="20" height="30" fill="blue"/></svg>"##;
    std::fs::write(&source, svg).unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    settle(&mut h);
    app(&mut h)
        .edit("Set generated symbol canvas", |project| {
            project.settings.canvas = [80, 48];
            project.settings.background = [0; 4];
            Ok(())
        })
        .unwrap();
    let before = app(&mut h).root_project().clone();
    let before_history = app(&mut h).doc.editor.undo_id();
    let id = ct_app::svg_artwork::import_file(app(&mut h), &source).unwrap();
    settle(&mut h);
    assert_eq!(app(&mut h).state.selection, vec![id]);
    let original = artwork(&mut h, id);
    assert_eq!(original.shapes.len(), 2);
    assert_eq!(original.shapes[0].transform, [2.0, 0.0, 0.0, 2.0, 5.0, 6.0]);
    assert_eq!(
        original.shapes[1].transform,
        [2.0, 0.0, 0.0, 2.0, 45.0, 11.0]
    );
    let imported = app(&mut h).root_project().clone();
    assert_eq!(imported.required_version(), 21);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), before_history);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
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
        .expect("red channel in actual SVG paint control")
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
    assert_eq!(artwork(&mut h, id).shapes[1], original.shapes[1]);
    let edited = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    assert_eq!(std::fs::read(&source).unwrap(), svg);
    let path = directory.path().join("embedded-symbol.ctproj");
    app(&mut h).doc.save_as(&path).unwrap();
    std::fs::remove_file(&source).unwrap();
    let reopened = ct_app::document::Document::open(&path).unwrap();
    assert_eq!(reopened.root_project(), &edited);
    let pixels = ct_engine::export::render_frame(
        reopened.root_project(),
        Time::from_millis(500),
        [80, 48],
        None,
    )
    .unwrap();
    // Both rectangles visibly extend left of their symbol viewport. The
    // second symbol's taller viewport adds five points of meet alignment.
    for (x, y, expected) in [
        (2, 10, [128, 0, 0, 255]),
        (20, 20, [128, 0, 0, 255]),
        (42, 20, [0, 0, 255, 255]),
        (60, 30, [0, 0, 255, 255]),
        (35, 20, [0; 4]),
        (50, 8, [0; 4]),
    ] {
        let at = (y * 80 + x) * 4;
        assert_eq!(&pixels[at..at + 4], &expected, "symbol pixel ({x}, {y})");
    }
}

#[test]
fn svg_dash_import_stroke_paint_undo_and_embedded_frame_scenario() {
    let _guard = UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("dash.svg");
    let svg = br#"<svg width="64" height="32"><path d="M4 12H60" fill="none" stroke="red" stroke-width="4" stroke-dasharray="8 4" stroke-dashoffset="2"/></svg>"#;
    std::fs::write(&source, svg).unwrap();
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    settle(&mut h);
    app(&mut h)
        .edit("Set generated dash canvas", |p| {
            p.settings.canvas = [64, 32];
            p.settings.background = [0; 4];
            Ok(())
        })
        .unwrap();
    let before = app(&mut h).root_project().clone();
    let before_history = app(&mut h).doc.editor.undo_id();
    let id = ct_app::svg_artwork::import_file(app(&mut h), &source).unwrap();
    settle(&mut h);
    let original = artwork(&mut h, id);
    let dash = original.shapes[0].stroke.unwrap().dash.unwrap();
    assert_eq!(dash.lengths(), &[8.0, 4.0]);
    assert_eq!(dash.offset(), 2.0);
    let imported = app(&mut h).root_project().clone();
    assert_eq!(imported.required_version(), 29);
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), before_history);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
    app(&mut h).set_selection(vec![id]);
    settle(&mut h);
    let label = ct_i18n::tr!("svg-paint-stroke", number = 1_i64);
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
        .expect("actual stroke red channel")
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
        .stroke
        .as_mut()
        .unwrap()
        .paint
        .override_color = Some([128, 0, 0, 255]);
    assert_eq!(artwork(&mut h, id), expected);
    assert_eq!(
        artwork(&mut h, id).shapes[0].stroke.unwrap().dash,
        Some(dash)
    );
    let edited = app(&mut h).root_project().clone();
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &imported);
    app(&mut h).state.run(Action::Redo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    let reset = format!("{}: {}", ct_i18n::tr("svg-reset-color"), label);
    h.get_by_role_and_label(Role::Button, &reset).scroll_to_me();
    settle(&mut h);
    h.get_by_role_and_label(Role::Button, &reset).click();
    settle(&mut h);
    assert_eq!(
        artwork(&mut h, id),
        original,
        "Reset keeps the authored dash"
    );
    app(&mut h).state.run(Action::Undo);
    settle(&mut h);
    assert_eq!(app(&mut h).root_project(), &edited);
    assert_eq!(std::fs::read(&source).unwrap(), svg);
    let saved = directory.path().join("embedded-dash.ctproj");
    app(&mut h).doc.save_as(&saved).unwrap();
    std::fs::remove_file(&source).unwrap();
    let reopened = ct_app::document::Document::open(&saved).unwrap();
    assert_eq!(reopened.root_project(), &edited);
    let raster = ct_engine::export::render_frame(
        reopened.root_project(),
        Time::from_millis(500),
        [64, 32],
        None,
    )
    .unwrap();
    for (x, on) in [(6, true), (12, false), (18, true), (24, false), (30, true)] {
        let at = (12 * 64 + x) * 4;
        assert_eq!(
            &raster[at..at + 4],
            &if on { [128, 0, 0, 255] } else { [0; 4] },
            "dash frame x={x}"
        );
    }
}

#[path = "svg_artwork/linear_gradients.rs"]
mod linear_gradients;

#[path = "svg_artwork/gradient_spread.rs"]
mod gradient_spread;

#[path = "svg_artwork/radial_gradients.rs"]
mod radial_gradients;

#[path = "svg_artwork/focal_gradients.rs"]
mod focal_gradients;

#[path = "svg_artwork/linear_transform.rs"]
mod linear_transform;

#[path = "svg_artwork/stop_opacity.rs"]
mod stop_opacity;

#[path = "svg_artwork/stop_style.rs"]
mod stop_style;

#[path = "svg_artwork/rect_clip.rs"]
mod rect_clip;
