//! Actual alpha proxy controls and central-canvas compositing over owned media.
use super::*;
use ct_model::{Time, effects::FreezeRegion};

#[path = "preview_proxy_alpha/pixels.rs"]
mod pixels;

pub fn flow() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("generated-alpha.mkv");
    // Bin preview opens an output device for audio media, so this UI fixture is
    // intentionally silent. The engine integration uses a manual PCM device.
    let info = proxy_alpha_generated::write(&source, false);
    let source_bytes = std::fs::read(&source).unwrap();
    assert!(info.audio.is_empty());
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    h.set_size(egui::vec2(3200.0, 2000.0));
    h.run_idle();
    // The native integration advertises its real device texture limit. Kittest
    // leaves RawInput at egui's conservative 2048 default unless supplied here.
    let texture_limit = app(&mut h)
        .canvas_renderer
        .as_ref()
        .unwrap()
        .gpu_context()
        .device
        .limits()
        .max_texture_dimension_2d as usize;
    assert!(texture_limit >= proxy_alpha_generated::SIZE[0] as usize);
    h.input_mut().max_texture_side = Some(texture_limit);
    h.step();
    app(&mut h)
        .media
        .configure_cache(Some(ct_app::media_cache::CacheConfig {
            directory: directory.path().join("cache"),
            max_bytes: 128 * 1024 * 1024,
        }));
    app(&mut h).edit("Generated alpha canvas", |p| {
        p.settings.canvas = proxy_alpha_generated::SIZE;
        p.settings.background = [16, 32, 64, 255];
        Ok(())
    });
    app(&mut h).import_files(vec![source.clone()]);
    wait(&mut h, "import", |a| {
        !a.media.is_busy() && a.project().media.len() == 1
    });
    let media = app(&mut h).project().media[0].id;
    let clip = app(&mut h)
        .add_media_to_timeline(media, 0, Time::ZERO)
        .unwrap();
    app(&mut h).edit("Generated frozen alpha region", |p| {
        let location = p.timeline.find(clip).unwrap();
        p.timeline.tracks[location.track].clips[location.index]
            .effects
            .freeze = Some(FreezeRegion {
            rect: [0.5, 0.0, 0.25, 0.5],
            frame: Time::from_millis(250),
            ..Default::default()
        });
        Ok(())
    });
    app(&mut h).state.selected_media = Some(media);
    app(&mut h).state.selection.clear();
    let ctx = h.ctx.clone();
    let at = Time::from_millis(750);
    app(&mut h).state.playhead = at;
    app(&mut h).open_preview(&ctx, media);
    app(&mut h).preview.as_mut().unwrap().player_mut().seek(at);
    wait(&mut h, "original bin picture", |a| {
        texture_width(a).is_some_and(|w| w > 1280)
    });
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let original = frame_export(app(&mut h), at);
    h.get_by_label("Generate preview proxy (720p)").click();
    wait(&mut h, "generation complete", |a| !a.proxies.busy());
    assert_eq!(
        app(&mut h).proxies.ready_streams(media),
        1,
        "actual Generate must support alpha, status: {:?}",
        app(&mut h).proxies.status(media)
    );
    wait(&mut h, "active bin and timeline proxy", |a| {
        texture_width(a) == Some(1280) && a.player.frame(clip).is_some_and(|f| f.width == 1280)
    });
    assert!(app(&mut h).proxies.enabled(media));
    let bin = app(&mut h)
        .preview
        .as_ref()
        .unwrap()
        .player()
        .current_frame()
        .unwrap()
        .0;
    assert_eq!(
        pixels::raw(&bin.rgba, bin.width, 800, 100),
        [96, 32, 80, 128]
    );
    assert_eq!(app(&mut h).player.frame_time(clip), Some(at));
    let generation = app(&mut h).media.get(media).unwrap().generation();
    // Both real players and the timeline's separate freeze decoder hold the
    // old bundle while the next profile is generated and atomically selected.
    for (profile, width, height) in [
        (ct_app::proxies::Profile::P360, 640, 360),
        (ct_app::proxies::Profile::P1080, 1920, 1080),
        (ct_app::proxies::Profile::P720, 1280, 720),
    ] {
        h.get_by_label(&format!("Generate preview proxy ({height}p)"))
            .click();
        wait(&mut h, "profile replacement in both players", |a| {
            !a.proxies.busy()
                && a.proxies.profile(media) == Some(profile)
                && texture_width(a) == Some(width as usize)
                && a.player.frames_ready()
                && a.player.frame(clip).is_some_and(|f| f.width == width)
        });
        let a = app(&mut h);
        let preview = a.preview.as_ref().unwrap().player();
        let bin = preview.current_frame().unwrap().0;
        assert_eq!(bin.pts, at);
        assert_eq!(preview.position(), at);
        assert!(!preview.is_playing());
        assert_eq!(
            pixels::raw(&bin.rgba, width, width * 5 / 8, height / 8),
            [96, 32, 80, 128]
        );
        let timeline = a.player.frame(clip).unwrap();
        assert_eq!(a.player.frame_time(clip), Some(at));
        assert!(!a.player.is_playing());
        assert_eq!(
            pixels::raw(&timeline.rgba, width, width * 5 / 8, height / 8),
            [48, 80, 112, 128]
        );
        assert_eq!(
            pixels::raw(&timeline.rgba, width, width * 5 / 8, height * 5 / 6),
            [96, 32, 80, 128]
        );
        assert_eq!(a.media.get(media).unwrap().generation(), generation);
        assert_eq!(a.root_project(), &before);
        assert_eq!(a.doc.editor.undo_id(), undo);
        assert!(frame_export(a, at) == original);
        h.get_by_label(&format!("Current profile: {height}p"));
        screenshot(&mut h, &format!("proxy-profile-alpha-{height}"));
    }
    assert_eq!(std::fs::read(&source).unwrap(), source_bytes);
    app(&mut h).close_preview();
    wait(&mut h, "frozen timeline composition", |a| {
        a.player.frames_ready()
    });
    pixels::canvas(&mut h);
    assert!(
        frame_export(app(&mut h), at) == original,
        "original frame export must retain alpha and source detail while proxy is active"
    );
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        app(&mut h).set_language(&ctx, Some(language));
        h.run_steps(3);
        h.get_by_label(&ct_i18n::tr("proxy-active"));
        pixels::canvas(&mut h);
        screenshot(&mut h, &format!("phase13-alpha-preview-proxy-{suffix}"));
    }
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
    h.get_by_label("Use original video").click();
    wait(&mut h, "original timeline restored", |a| {
        !a.proxies.enabled(media) && a.player.frame(clip).is_some_and(|f| f.width > 1280)
    });
    pixels::canvas(&mut h);
    h.get_by_label("Use preview proxy").click();
    wait(&mut h, "proxy enabled again", |a| {
        a.proxies.enabled(media) && a.player.frame(clip).is_some_and(|f| f.width == 1280)
    });
    pixels::canvas(&mut h);
    h.get_by_label("Remove preview proxy").click();
    wait(&mut h, "proxy removed", |a| {
        !a.proxies.busy()
            && a.proxies.ready_streams(media) == 0
            && a.player.frame(clip).is_some_and(|f| f.width > 1280)
    });
    assert!(!app(&mut h).proxies.enabled(media));
    assert_eq!(app(&mut h).state.playhead, at);
    assert!(!app(&mut h).player.is_playing());
    assert_eq!(app(&mut h).root_project(), &before);
    assert_eq!(app(&mut h).doc.editor.undo_id(), undo);
    drop(h);
    directory.close().unwrap();
}

fn texture_width(a: &EditorApp) -> Option<usize> {
    a.preview
        .as_ref()?
        .texture()
        .map(|texture| texture.size()[0])
}

fn frame_export(a: &EditorApp, at: Time) -> Vec<u8> {
    let gpu = a.canvas_renderer.as_ref().unwrap().gpu_context();
    let rgba = ct_engine::export::render_frame(
        a.root_project(),
        at,
        proxy_alpha_generated::SIZE,
        Some(&gpu),
    )
    .unwrap();
    assert_eq!(pixels::raw(&rgba, 2560, 2100, 900), [0, 0, 0, 255]);
    assert_eq!(pixels::raw(&rgba, 2560, 2101, 900), [255, 255, 255, 255]);
    rgba
}

fn wait(
    h: &mut Harness<'static, Option<EditorApp>>,
    stage: &str,
    mut ready: impl FnMut(&EditorApp) -> bool,
) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        h.step();
        if ready(app(h)) {
            h.step();
            return;
        }
        assert!(
            std::time::Instant::now() < until,
            "alpha proxy UI stage: {stage}"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
