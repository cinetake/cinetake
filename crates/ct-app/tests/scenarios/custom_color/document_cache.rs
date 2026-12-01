//! A previous document must not exhaust a newly opened picture's pipeline budget.
use super::*;
use ct_model::custom_color::{CustomColorEffect, CustomColorPackage};
use ct_model::{ClipId, MediaId, MediaItem, Project};

fn effect(expression: &str) -> CustomColorEffect {
    CustomColorPackage::parse(
        &serde_json::to_vec(&serde_json::json!({
            "version": 1,
            "profile": "clip-color-v1",
            "name": "Generated document cache control",
            "author": "Generated test fixture",
            "license": "CC0-1.0",
            "expression": expression,
            "parameters": [],
            "required_capabilities": ["clip-color"]
        }))
        .unwrap(),
    )
    .unwrap()
    .defaults()
}

fn project(item: &MediaItem, expressions: &[String]) -> (Project, Vec<ClipId>) {
    let mut project = Project::default();
    project.settings.canvas = [64, 36];
    project.media.push(item.clone());
    let ids = expressions
        .iter()
        .enumerate()
        .map(|(index, expression)| {
            let mut clip = EditorApp::clip_for_media(item, Time::from_seconds(index as f64));
            clip.duration = Time::from_seconds(1.0);
            clip.effects.custom_color = Some(effect(expression));
            project.timeline.insert_clip(0, clip).unwrap()
        })
        .collect();
    (project, ids)
}

fn seek_picture(h: &mut Harness<'static, Option<EditorApp>>, id: ClipId, time: Time) {
    app(h).state.playhead = time;
    run_until(h, |app| {
        !app.player.is_playing()
            && app.player.position() == time
            && app.player.frame(id).is_some()
            && app.player.frames_ready()
    });
}

fn canvas_pixel(h: &mut Harness<'static, Option<EditorApp>>) -> [u8; 4] {
    let center = app(h).state.canvas.last_view.center();
    let capture = h.render().unwrap();
    capture.get_pixel(center.x as u32, center.y as u32).0
}

#[test]
fn custom_color_document_open_retires_previous_pipeline_budget() {
    let _guard = crate::UI_SCENARIOS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let owned = crate::failure_artifacts::FailureArtifacts::new("ct-custom-color-documents-");
    let image = owned.path().join("owned.png");
    image::RgbaImage::from_pixel(32, 18, image::Rgba([230, 40, 60, 255]))
        .save(&image)
        .unwrap();
    let item = MediaItem {
        id: MediaId(1),
        path: image.clone(),
        name: "Generated color picture".into(),
        info: ct_media::probe(&image).unwrap(),
        cursor: None,
        provenance: None,
    };
    let expressions: Vec<_> = (1..=32)
        .map(|index| format!("vec3f({:.6})", f64::from(index) / 64.0))
        .collect();
    let (first, first_ids) = project(&item, &expressions);
    let (second, second_ids) = project(&item, &["vec3f(1.0) - rgb".to_owned()]);
    let first_path = owned.path().join("first.ctproj");
    let second_path = owned.path().join("second.ctproj");
    first.save(&first_path).unwrap();
    second.save(&second_path).unwrap();
    let paths = [image, first_path.clone(), second_path.clone()];
    let original_bytes = paths.each_ref().map(|path| std::fs::read(path).unwrap());

    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(1280.0, 900.0));
    h.run_idle();
    app(&mut h).request(ct_app::app::Pending::Open(Some(first_path)));
    assert!(app(&mut h).state.pending.is_none());
    assert!(!app(&mut h).doc.is_dirty());
    for (index, id) in first_ids.into_iter().enumerate() {
        seek_picture(&mut h, id, Time::from_seconds(index as f64 + 0.5));
        let pixel = canvas_pixel(&mut h);
        assert_eq!(pixel[0], pixel[1], "first document expression {index}");
        assert_eq!(pixel[1], pixel[2], "first document expression {index}");
        assert!((1..=128).contains(&pixel[0]));
        assert_eq!(pixel[3], 255);
    }
    let first_document = app(&mut h).doc.instance_id();
    app(&mut h).request(ct_app::app::Pending::Open(Some(second_path.clone())));
    assert!(app(&mut h).state.pending.is_none());
    assert_ne!(app(&mut h).doc.instance_id(), first_document);
    assert_eq!(app(&mut h).doc.path.as_deref(), Some(second_path.as_path()));
    let time = Time::from_seconds(0.5);
    seek_picture(&mut h, second_ids[0], time);
    // This is the original canvas renderer immediately after Open, before any
    // Review, Apply, manual retry or renderer replacement could repair its cache.
    assert_eq!(canvas_pixel(&mut h), [25, 215, 195, 255]);
    let saved = app(&mut h).root_project().clone();
    let history = app(&mut h).doc.editor.undo_id();
    assert!(!app(&mut h).doc.is_dirty());
    assert!(!app(&mut h).doc.editor.can_undo());
    assert!(!app(&mut h).doc.editor.can_redo());
    let exported = ct_engine::export::render_frame(&saved, time, [64, 36], None).unwrap();
    let pixel = (18 * 64 + 32) * 4;
    assert_eq!(&exported[pixel..pixel + 4], &[25, 215, 195, 255]);

    app(&mut h).set_selection(vec![second_ids[0]]);
    h.run_idle();
    click(&mut h, Role::Button, "custom-color-title");
    click(&mut h, Role::Button, "custom-color-preview");
    let center = h
        .get_by_role_and_label(Role::Image, &ct_i18n::tr("custom-color-preview"))
        .rect()
        .center();
    assert_eq!(
        h.render()
            .unwrap()
            .get_pixel(center.x as u32, center.y as u32)
            .0,
        [25, 215, 195, 255]
    );
    click(&mut h, Role::Button, "prefs-apply");
    assert_eq!(app(&mut h).root_project(), &saved);
    assert_eq!(app(&mut h).doc.editor.undo_id(), history);
    assert!(!app(&mut h).doc.editor.can_undo());
    assert!(!app(&mut h).doc.editor.can_redo());
    assert!(!app(&mut h).doc.is_dirty());
    assert_eq!(canvas_pixel(&mut h), [25, 215, 195, 255]);
    for (path, bytes) in paths.iter().zip(&original_bytes) {
        assert_eq!(&std::fs::read(path).unwrap(), bytes);
    }
    ct_i18n::set_language(Language::English);
}
