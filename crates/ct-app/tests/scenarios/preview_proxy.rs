//! Visible proxy controls must be connected to real playback, not just a generator.
use super::*;
use ct_app::ui::media_bin::commands::Command;
use ct_model::Time;

#[path = "preview_proxy/pixels.rs"]
mod pixels;

pub fn flow() {
    flow_with_batch(false);
}

pub fn batch_flow() {
    flow_with_batch(true);
}

fn flow_with_batch(batch: bool) {
    let directory = failure_artifacts::FailureArtifacts::new("ct-proxy-players-");
    let source = directory.path().join("generated-preview-proxy.mkv");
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
        .arg("testsrc2=s=1600x900:r=10:d=1")
        .args(["-an", "-c:v", "ffv1", "-pix_fmt", "yuv444p"])
        .arg(&source)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "generated media: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(ct_media::probe(&source).unwrap().audio.is_empty());
    let mut h = harness_with_playback(Language::English, ThemeChoice::Dark, false);
    // Leave enough preview area to observe the 1080p cap independently of the
    // normal fitted decode size chosen by the canvas layout.
    h.set_size(egui::vec2(3200.0, 2000.0));
    h.run_idle();
    app(&mut h)
        .doc
        .checkpoint_recovery_in(&directory.path().join("autosave"))
        .unwrap();
    app(&mut h).state.library.root = Some(directory.path().join("library"));
    app(&mut h)
        .media
        .configure_cache(Some(ct_app::media_cache::CacheConfig {
            directory: directory.path().join("cache"),
            max_bytes: 256 * 1024 * 1024,
        }));
    app(&mut h).import_files(vec![source]);
    wait(&mut h, "import", |a| {
        !a.media.is_busy() && a.project().media.len() == 1
    });
    let media = app(&mut h).project().media[0].id;
    let clip = app(&mut h)
        .add_media_to_timeline(media, 0, Time::ZERO)
        .unwrap();
    app(&mut h).state.selected_media = Some(media);
    h.run_idle();
    let ctx = h.ctx.clone();
    let at = Time::from_millis(600);
    app(&mut h).state.playhead = at;
    app(&mut h).open_preview(&ctx, media);
    app(&mut h).preview.as_mut().unwrap().player_mut().seek(at);
    wait(&mut h, "initial picture", |a| {
        texture_width(a).is_some_and(|width| width > 1280)
    });
    // The first picture makes the canvas request its fitted decode size. Wait
    // for a fresh request after that layout; the first native-sized image is not
    // the settled original representation against which toggling is compared.
    let initial_serial = app(&mut h)
        .preview
        .as_ref()
        .unwrap()
        .player()
        .current_frame()
        .unwrap()
        .1;
    app(&mut h).preview.as_mut().unwrap().player_mut().seek(at);
    wait(&mut h, "settled original", |a| {
        a.preview
            .as_ref()
            .unwrap()
            .player()
            .current_frame()
            .is_some_and(|(_, serial)| serial > initial_serial)
            && texture_width(a).is_some_and(|width| width > 1280)
    });
    let original_width = texture_width(app(&mut h)).unwrap();
    let before = app(&mut h).root_project().clone();
    let undo = app(&mut h).doc.editor.undo_id();
    let original_exports = export_pixels(app(&mut h), at, directory.path(), "original");
    generate(&mut h, 720, batch);
    wait(&mut h, "generated bin picture", |a| {
        a.proxies.ready_streams(media) == 1 && texture_width(a) == Some(1280)
    });
    assert!(app(&mut h).proxies.enabled(media));
    wait(&mut h, "timeline proxy", |a| {
        a.player
            .frame(clip)
            .is_some_and(|frame| frame.width == 1280)
    });
    assert_eq!(app(&mut h).player.frame_time(clip), Some(at));
    assert_paused(app(&mut h), at);
    pixels::check(&mut h);
    assert!(
        export_pixels(app(&mut h), at, directory.path(), "proxy-enabled") == original_exports,
        "frame export and decoded video/GIF must retain original detail while both players use proxies"
    );
    for (height, width) in [(360, 640), (1080, 1600), (720, 1280)] {
        generate(&mut h, height, batch);
        wait(&mut h, "profile switch", |a| {
            !a.proxies.busy()
                && texture_width(a) == Some(width)
                && a.player
                    .frame(clip)
                    .is_some_and(|f| f.width as usize == width)
        });
        assert_paused(app(&mut h), at);
        assert_eq!(app(&mut h).player.frame_time(clip), Some(at));
        assert!(
            export_pixels(
                app(&mut h),
                at,
                directory.path(),
                &format!("profile-{height}")
            ) == original_exports,
            "spatial proxy selection must not enter frame/video/GIF exports"
        );
    }
    // A representation change retires the uploaded old frame immediately,
    // before a subsequent frame can paint it under the new source selection.
    Command::UseOriginal.execute(app(&mut h), &ctx);
    assert!(app(&mut h).preview.as_ref().unwrap().texture().is_none());
    wait(&mut h, "restored original", |a| {
        texture_width(a) == Some(original_width)
    });
    assert_paused(app(&mut h), at);
    h.get_by_label("Use preview proxy").click();
    wait(&mut h, "reenabled proxy", |a| {
        texture_width(a) == Some(1280)
    });
    assert_paused(app(&mut h), at);
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::German, "de"),
        (Language::Russian, "ru"),
    ] {
        app(&mut h).set_language(&ctx, Some(language));
        h.run_steps(3);
        h.get_by_label(&ct_i18n::tr("proxy-active"));
        h.get_by_label(&ct_i18n::tr("proxy-hint"));
        let scenario = if batch {
            "preview-proxy-batch"
        } else {
            "preview-proxy"
        };
        screenshot(&mut h, &format!("phase13-{scenario}-{suffix}"));
    }
    app(&mut h).set_language(&ctx, Some(Language::English));
    h.run_idle();
    // The command palette and visible controls share enabled state and identity.
    let all = ct_app::palette_commands::all();
    for command in [
        Command::GenerateProxy,
        Command::GenerateProxy360,
        Command::GenerateProxy1080,
        Command::UseProxy,
        Command::UseOriginal,
        Command::CancelProxy,
        Command::RemoveProxy,
    ] {
        assert!(all.contains(&ct_app::palette_commands::Command::Media(command)));
    }
    h.get_by_label("Remove preview proxy").click();
    wait(&mut h, "removed proxy", |a| {
        !a.proxies.busy()
            && a.proxies.ready_streams(media) == 0
            // Translations can widen the tool panel, changing the canvas fit.
            // Original detail must still exceed the proxy's hard 1280 px cap.
            && texture_width(a).is_some_and(|width| width > 1280)
    });
    assert!(!app(&mut h).proxies.enabled(media));
    assert_paused(app(&mut h), at);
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

fn assert_paused(a: &EditorApp, at: Time) {
    let player = a.preview.as_ref().unwrap().player();
    assert_eq!(player.position(), at);
    assert_eq!(player.current_frame().unwrap().0.pts, at);
    assert!(!player.is_playing());
}

fn export_pixels(a: &EditorApp, at: Time, directory: &std::path::Path, name: &str) -> Vec<Vec<u8>> {
    use ct_engine::export::{ExportJob, ExportKind, OutputFit, PassMode};
    use ct_media::{Container, MuxOptions, RateControl, VideoDecoder};
    use std::sync::atomic::AtomicBool;
    let size = [1600, 900];
    let mut pictures =
        vec![ct_engine::export::render_frame(a.root_project(), at, size, None).unwrap()];
    for (suffix, kind) in [
        (
            "mkv",
            ExportKind::Video {
                encoder: "libx264rgb".into(),
                rate: RateControl::Quality(0),
                preset: Some("ultrafast".into()),
                keyframe_interval: Some(1),
                audio: None,
                passes: PassMode::Single,
                software_fallback: None,
            },
        ),
        ("gif", ExportKind::Gif),
    ] {
        let path = directory.join(format!("{name}.{suffix}"));
        let job = ExportJob {
            captions: Default::default(),
            mux: MuxOptions {
                container: if suffix == "gif" {
                    Container::Gif
                } else {
                    Container::Matroska
                },
                fast_start: false,
            },
            fit: OutputFit::Contain,
            path: path.clone(),
            range: (at, at + Time::from_millis(100)),
            size,
            frame_rate: ct_model::FrameRate::new(10, 1),
            kind,
            chapters: false,
            mark_synthetic: true,
        };
        ct_app::export_presets::export_new_file(
            a.root_project(),
            &job,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        let mut decoded = VideoDecoder::open(&path, None).unwrap();
        let frame = decoded.next_frame().unwrap().unwrap();
        assert_eq!([frame.width, frame.height], size);
        pictures.push(frame.rgba);
    }
    pictures
}

fn wait(
    h: &mut Harness<'static, Option<EditorApp>>,
    stage: &str,
    mut done: impl FnMut(&EditorApp) -> bool,
) {
    let start = std::time::Instant::now();
    loop {
        h.step();
        if done(app(h)) {
            h.step();
            return;
        }
        let a = app(h);
        assert!(
            start.elapsed().as_secs() < 20,
            "{stage}: width={:?}, proxy={:?}, frame={:?}",
            texture_width(a),
            a.state.selected_media.map(|media| a.proxies.status(media)),
            a.preview
                .as_ref()
                .and_then(|p| p.player().current_frame())
                .map(|(f, serial)| (f.width, f.pts, serial))
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// The batch reaches both real players through the same visible picker used by
/// the selection scenario, then hides its nonmodal report before pixel checks.
fn generate(h: &mut Harness<'static, Option<EditorApp>>, height: u32, batch: bool) {
    if !batch {
        h.get_by_label(&format!("Generate preview proxy ({height}p)"))
            .click();
        return;
    }
    let name = app(h).root_project().media[0].name.clone();
    h.get_by_label("Generate proxy batch…").click();
    h.run_steps(3);
    h.get_by_role_and_label(egui::accesskit::Role::CheckBox, &format!("Include {name}"))
        .click();
    h.run_steps(3);
    h.get_by_label(&format!("{height}p")).click();
    h.run_steps(3);
    h.get_by_label("Start proxy batch").click();
    h.run_steps(3);
    h.get_by_label("Hide proxy batch").click();
    h.run_steps(3);
}
