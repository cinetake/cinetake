use super::*;
use ui::{project_props::commands as watermark, visual_fx::commands as visual};

#[test]
fn lut_picker_continuation_rejects_invalid_files_and_preserves_strength_in_one_undo() {
    let _language = english();
    let directory = tempfile::tempdir().unwrap();
    let good = directory.path().join("identity.cube");
    std::fs::write(
        &good,
        "LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n",
    )
    .unwrap();
    let invalid = directory.path().join("invalid.cube");
    std::fs::write(&invalid, "LUT_3D_SIZE 2\n0 0 0\n").unwrap();
    let mut source = clip(false);
    source.effects.lut = Some(ct_model::effects::LutFilter {
        path: "old.cube".into(),
        strength: 0.4,
    });
    let (_, mut app, id) = app_fixture(source);
    let before = app.project().clone();
    let undo = app.doc.editor.undo_id();
    assert!(!visual::choose_lut_path(&mut app, invalid));
    assert_eq!(app.project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert!(visual::choose_lut_path(&mut app, good.clone()));
    let filter = app
        .project()
        .timeline
        .clip(id)
        .unwrap()
        .effects
        .lut
        .as_ref()
        .unwrap();
    assert_eq!(filter.path, good);
    assert_eq!(filter.strength, 0.4);
    assert!(app.doc.editor.undo());
    assert_eq!(app.project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    app.edit("Lock", |project| {
        project.timeline.tracks[0].locked = true;
        Ok(())
    });
    let before = app.project().clone();
    let undo = app.doc.editor.undo_id();
    assert!(!visual::choose_lut_path(&mut app, good));
    assert_eq!(app.project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
}

#[test]
fn watermark_picker_continuation_checks_real_images_before_adding_or_replacing() {
    let _language = english();
    let directory = tempfile::tempdir().unwrap();
    let image = directory.path().join("watermark.ppm");
    let mut pixels = b"P6\n2 2\n255\n".to_vec();
    pixels.extend_from_slice(&[230, 40, 20, 20, 210, 40, 30, 50, 220, 240, 230, 20]);
    std::fs::write(&image, pixels).unwrap();
    let invalid = directory.path().join("broken.png");
    std::fs::write(&invalid, b"not an image").unwrap();
    let (_, mut app, _) = app_fixture(clip(false));
    let before = app.project().clone();
    let undo = app.doc.editor.undo_id();
    assert!(!watermark::choose_image_path(&mut app, invalid.clone()));
    assert_eq!(app.project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert!(watermark::choose_image_path(&mut app, image.clone()));
    assert_eq!(
        app.root_project().settings.watermark.as_ref().unwrap().path,
        image
    );
    assert!(app.doc.editor.undo());
    assert_eq!(app.project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    assert!(app.doc.editor.redo());
    app.edit_root("Watermark settings", |project| {
        let watermark = project.settings.watermark.as_mut().unwrap();
        watermark.opacity = 0.42;
        watermark.anchor = ct_model::project::Anchor::TopLeft;
        Ok(())
    });
    let before = app.root_project().clone();
    let undo = app.doc.editor.undo_id();
    assert!(!watermark::choose_image_path(&mut app, invalid));
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
    let replacement = directory.path().join("replacement.ppm");
    std::fs::copy(&image, &replacement).unwrap();
    assert!(watermark::choose_image_path(&mut app, replacement.clone()));
    let current = app.root_project().settings.watermark.as_ref().unwrap();
    assert_eq!(current.path, replacement);
    assert_eq!(current.opacity, 0.42);
    assert_eq!(current.anchor, ct_model::project::Anchor::TopLeft);
    assert!(app.doc.editor.undo());
    assert_eq!(app.root_project(), &before);
    assert_eq!(app.doc.editor.undo_id(), undo);
}
