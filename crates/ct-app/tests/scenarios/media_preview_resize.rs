//! Real canvas requests, paused decoder refresh, texture upload and GPU drawing.
use super::*;
use ct_model::Time;

pub fn flow() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("generated-paused-preview.mkv");
    let result = std::process::Command::new(ffmpeg_tools::tool("ffmpeg"))
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-n",
            "-f",
            "lavfi",
            "-i",
        ])
        .arg("color=c=0x1AD650:s=1600x900:r=10:d=1")
        .args(["-an", "-c:v", "ffv1", "-pix_fmt", "yuv444p"])
        .arg(&source)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "generated video: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(ct_media::probe(&source).unwrap().audio.is_empty());
    // Compare the uploaded picture with independently decoded source pixels;
    // the fixture encoder's YUV conversion need not reproduce its RGB name.
    let color = {
        let mut reference = ct_media::VideoDecoder::open(&source, None).unwrap();
        reference.frame_at(Time::ZERO).unwrap().unwrap().pixel(0, 0)
    };
    assert!(color[1] > 140 && color[0] < 50 && color[2] < 110);

    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        let mut h = harness_with_playback(language, ThemeChoice::Dark, false);
        h.set_size(egui::vec2(960.0, 700.0));
        h.run_idle();
        app(&mut h).media.configure_cache(None);
        app(&mut h).import_files(vec![source.clone()]);
        run_until(&mut h, |a| {
            !a.media.is_busy()
                && a.media
                    .entries()
                    .first()
                    .is_some_and(|e| e.thumbnail.is_some())
        });
        let media = app(&mut h).project().media[0].id;
        let before = app(&mut h).root_project().clone();
        let undo = app(&mut h).doc.editor.undo_id();
        let revision = app(&mut h).doc.editor.revision();
        let ctx = h.ctx.clone();
        app(&mut h).open_preview(&ctx, media);
        // No synthetic seek may accidentally refresh the changed size. The
        // actual canvas must request its smaller limit and update the texture.
        run_until(&mut h, |a| {
            texture_size(a).is_some_and(|s| s[0] > 0 && s[0] < 960)
        });
        let small = texture_size(app(&mut h)).unwrap();
        let at = Time::from_millis(600);
        app(&mut h).preview.as_mut().unwrap().player_mut().seek(at);
        run_until(&mut h, |a| {
            a.preview
                .as_ref()
                .unwrap()
                .player()
                .current_frame()
                .is_some_and(|(f, _)| f.pts == at)
        });
        check_pixels(&mut h, color);

        h.set_size(egui::vec2(1600.0, 1000.0));
        run_until(&mut h, |a| {
            texture_size(a).is_some_and(|s| s[0] > small[0] && s[1] > small[1])
        });
        assert_paused(&mut h, at);
        check_pixels(&mut h, color);
        screenshot(&mut h, &format!("phase13-media-preview-resize-{suffix}"));

        h.set_size(egui::vec2(960.0, 700.0));
        run_until(&mut h, |a| texture_size(a) == Some(small));
        assert_paused(&mut h, at);
        check_pixels(&mut h, color);
        let serial = app(&mut h)
            .preview
            .as_ref()
            .unwrap()
            .player()
            .current_frame()
            .unwrap()
            .1;
        for _ in 0..6 {
            h.step();
        }
        assert_eq!(
            app(&mut h)
                .preview
                .as_ref()
                .unwrap()
                .player()
                .current_frame()
                .unwrap()
                .1,
            serial,
            "unchanged canvas must not keep uploading new video frames"
        );
        assert_eq!(app(&mut h).root_project(), &before);
        assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
        assert_eq!(app(&mut h).doc.editor.revision(), revision);
        app(&mut h).preview = None;
        drop(h);
    }
    std::fs::remove_file(&source).unwrap();
    directory.close().unwrap();
}

fn texture_size(app: &EditorApp) -> Option<[usize; 2]> {
    app.preview.as_ref()?.texture().map(|t| t.size())
}

fn assert_paused(h: &mut Harness<'static, Option<EditorApp>>, at: Time) {
    let preview = app(h).preview.as_ref().unwrap();
    assert!(preview.error.is_none());
    assert!(!preview.player().is_playing());
    assert_eq!(preview.player().position(), at);
    assert_eq!(preview.player().current_frame().unwrap().0.pts, at);
}

fn check_pixels(h: &mut Harness<'static, Option<EditorApp>>, color: [u8; 4]) {
    let image = h.render().expect("actual paused media preview GPU render");
    // Both fixture window sizes put this region in the central preview. Exclude
    // the media-bin thumbnail, which can itself contain more than 5,000 pixels.
    let (width, height) = image.dimensions();
    let green = image
        .enumerate_pixels()
        .filter(|(x, y, p)| {
            (width / 2..width * 3 / 4).contains(x)
                && (height / 8..height / 2).contains(y)
                && p.0.iter().zip(color).all(|(a, b)| a.abs_diff(b) <= 2)
        })
        .count();
    assert!(
        green > 5_000,
        "the generated video must occupy a visible canvas area: {green} pixels"
    );
}
