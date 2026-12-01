//! Actual bounded bin upload and visible GPU pixels from a silent owned source.
use super::*;
use ct_model::Time;

pub fn flow() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("generated-preview-limit.mkv");
    preview_limit_generated::write(&source, preview_limit_generated::SIZE);
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(2200.0, 1000.0));
    h.run_idle();
    let real_limit = app(&mut h)
        .canvas_renderer
        .as_ref()
        .unwrap()
        .gpu_context()
        .device
        .limits()
        .max_texture_dimension_2d;
    assert!(real_limit >= 1281);
    // A backend may advertise a conservative cap below its physical device.
    // The generated1536px source exceeds this actual advertised upload boundary.
    h.input_mut().max_texture_side = Some(1024);
    h.step();
    app(&mut h).media.configure_cache(None);
    app(&mut h).import_files(vec![source]);
    run_until(&mut h, |a| !a.media.is_busy() && !a.media.is_settling());
    let media = app(&mut h).project().media[0].id;
    let original = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let revision = app(&mut h).doc.editor.revision();
    let ctx = h.ctx.clone();
    app(&mut h).open_preview(&ctx, media);
    // No preemptive request_size/seek is allowed before the first real upload.
    run_until(&mut h, |a| width(a) == Some(1024));
    pixels(&mut h);
    let at = Time::from_millis(500);
    app(&mut h).preview.as_mut().unwrap().player_mut().seek(at);
    run_until(&mut h, |a| {
        a.preview
            .as_ref()
            .unwrap()
            .player()
            .current_frame()
            .is_some_and(|(frame, _)| frame.pts == at)
    });

    // Egui's font atlas requires at least 1024; nonmultiples still test rounding.
    for cap in [1151, 1281, 1024] {
        h.input_mut().max_texture_side = Some(cap);
        h.step();
        assert!(width(app(&mut h)).is_none_or(|width| width <= cap));
        run_until(&mut h, |a| width(a) == Some(cap));
        let preview = app(&mut h).preview.as_ref().unwrap();
        assert_eq!(preview.player().position(), at);
        assert!(!preview.player().is_playing());
        assert!(preview.error.is_none());
        pixels(&mut h);
    }
    let serial = app(&mut h)
        .preview
        .as_ref()
        .unwrap()
        .player()
        .current_frame()
        .unwrap()
        .1;
    h.run_steps(6);
    assert_eq!(
        app(&mut h)
            .preview
            .as_ref()
            .unwrap()
            .player()
            .current_frame()
            .unwrap()
            .1,
        serial
    );
    assert_eq!(app(&mut h).root_project(), &original);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    assert_eq!(app(&mut h).doc.editor.revision(), revision);
    assert_eq!(original.media[0].info.video[0].width, 1536);
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        app(&mut h).set_language(&ctx, Some(language));
        h.run_steps(3);
        pixels(&mut h);
        screenshot(&mut h, &format!("phase13-preview-upload-limit-{suffix}"));
    }
    drop(h);
    directory.close().unwrap();
}

fn width(a: &EditorApp) -> Option<usize> {
    a.preview
        .as_ref()?
        .texture()
        .map(|texture| texture.size()[0])
}

fn pixels(h: &mut Harness<'static, Option<EditorApp>>) {
    let image = h.render().expect("actual GPU upload-bound preview");
    let (width, height) = image.dimensions();
    for color in [[32, 192, 64, 255], [192, 48, 32, 255]] {
        let count = image
            .enumerate_pixels()
            .filter(|(x, y, p)| {
                // This central area excludes the bin's source-colored thumbnail.
                (width / 3..width * 5 / 6).contains(x)
                    && (height / 8..height * 3 / 4).contains(y)
                    && p.0.iter().zip(color).all(|(a, b)| a.abs_diff(b) <= 2)
            })
            .count();
        assert!(
            count > 500,
            "both generated color fields must be painted on the canvas: {color:?}, {count}"
        );
    }
}
