use super::fixture::{Fixture, near, pixel, wait};
use ct_engine::TimelinePlayer;
use ct_engine::composition::build_scene;
use ct_engine::export::{ExportFrames, ExportJob, ExportKind, export, render_frame};
use ct_engine::preview_sources::PreviewSources;
use ct_engine::scene_cache::SceneCache;
use ct_media::{Container, MuxOptions, RateControl, VideoDecoder};
use ct_model::effects::FreezeRegion;
use ct_model::{FrameRate, Speed, Time};
use ct_render::{Compositor, RenderTarget};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

#[test]
fn alpha_timeline_freeze_blends_both_times_and_export_keeps_original_detail() {
    let fixture = Fixture::new();
    let binding = fixture.proxy();
    let (mut project, id) = fixture.project();
    let clip = &mut project.timeline.tracks[0].clips[0];
    clip.source_in = Time::from_millis(250);
    clip.duration = Time::from_millis(375);
    clip.speed = Speed::from_factor(2.0);
    clip.effects.freeze = Some(FreezeRegion {
        rect: [0.5, 0.0, 0.25, 0.5],
        frame: Time::from_millis(250),
        ..Default::default()
    });
    project.timeline.validate().unwrap();
    let original = Arc::new(project);
    let before = serde_json::to_vec(&*original).unwrap();
    let at = Time::from_millis(250); // source .25 + 2 * .25 = .75, frozen .25.
    let mut player = TimelinePlayer::new(original.clone(), None, || {});
    player.set_max_frame_size(Some((2560, 1440)));
    player.set_preview_sources(PreviewSources::new(vec![binding]).unwrap());
    player.seek(at);
    wait(|| {
        player.update();
        player.frames_ready()
    });
    let frame = player.frame(id).unwrap();
    assert_eq!([frame.width, frame.height], [1280, 720]);
    assert_eq!(player.frame_time(id), Some(Time::from_millis(750)));
    for (x, y, expected) in [
        (100, 100, [0, 0, 0, 0]),
        (400, 100, [60, 20, 10, 64]),
        (800, 100, [48, 80, 112, 128]),
        (800, 600, [96, 32, 80, 128]),
        (1200, 100, [32, 224, 96, 255]),
        (1050, 450, [128, 128, 128, 255]),
    ] {
        near(pixel(&frame.rgba, frame.width, x, y), expected, 0);
    }

    let gpu = ct_render::headless_device().unwrap();
    let target = RenderTarget::new(&gpu.device, super::generated::SIZE);
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let mut cache = SceneCache::new();
    let scene = build_scene(&original, at, 1.0, &mut cache, |clip| player.frame(clip));
    compositor.render(&scene, &target);
    let preview = target.read_rgba(&gpu.device, &gpu.queue);
    check_blend(&preview, "proxy GPU composition");
    near(pixel(&preview, 2560, 2100, 900), [128, 128, 128, 255], 1);
    near(pixel(&preview, 2560, 2101, 900), [128, 128, 128, 255], 1);

    let mut frames = ExportFrames::new((2560, 1440));
    let original_frame = frames.frame(&original, id, at).unwrap();
    assert_eq!([original_frame.width, original_frame.height], [2560, 1440]);
    near(
        pixel(&original_frame.rgba, 2560, 1600, 200),
        [48, 80, 112, 128],
        0,
    );
    let rendered = render_frame(&original, at, super::generated::SIZE, Some(&gpu)).unwrap();
    check_blend(&rendered, "original frame export");
    check_original_detail(&rendered);
    let output = fixture.path("encoded.mkv");
    let job = ExportJob {
        path: output.clone(),
        range: (at, at + Time::from_millis(125)),
        size: super::generated::SIZE,
        frame_rate: FrameRate::new(8, 1),
        kind: ExportKind::Video {
            encoder: "libx264rgb".into(),
            rate: RateControl::Quality(0),
            preset: Some("ultrafast".into()),
            keyframe_interval: Some(1),
            audio: None,
            passes: Default::default(),
            software_fallback: None,
        },
        chapters: false,
        captions: Default::default(),
        fit: Default::default(),
        mux: MuxOptions {
            container: Container::Matroska,
            fast_start: false,
        },
        mark_synthetic: true,
    };
    export(&original, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
    {
        let mut decoded = VideoDecoder::open(&output, None).unwrap();
        let encoded = decoded.next_frame().unwrap().unwrap();
        assert_eq!([encoded.width, encoded.height], super::generated::SIZE);
        assert_eq!(encoded.pts, Time::ZERO);
        check_blend(&encoded.rgba, "decoded original video export");
        check_original_detail(&encoded.rgba);
        assert!(decoded.next_frame().unwrap().is_none());
    }

    player.seek(Time::ZERO);
    wait(|| {
        player.update();
        player.frames_ready()
    });
    assert_eq!(player.frame_time(id), Some(Time::from_millis(250)));
    let back = player.frame(id).unwrap();
    near(
        pixel(&back.rgba, back.width, 800, 600),
        [48, 80, 112, 128],
        0,
    );
    player.set_preview_sources(PreviewSources::default());
    assert!(player.frame(id).is_none());
    wait(|| {
        player.update();
        player.frames_ready()
    });
    assert_eq!(player.frame(id).unwrap().width, 2560);
    assert_eq!(player.position(), Time::ZERO);
    assert!(!player.is_playing());
    assert!(player.take_preview_event().is_none());
    assert_eq!(serde_json::to_vec(&*original).unwrap(), before);
}

fn check_blend(rgba: &[u8], route: &str) {
    assert_eq!(rgba.len(), 2560 * 1440 * 4, "{route}");
    // Independent straight source-over values for background [16,32,64].
    // The frozen and moving half-alpha patches deliberately have distinct RGB.
    for (x, y, expected) in [
        (200, 200, [16, 32, 64, 255]),
        (800, 200, [72, 44, 58, 255]),
        (1600, 200, [56, 96, 144, 255]),
        (1600, 1200, [104, 48, 112, 255]),
        (2400, 200, [32, 224, 96, 255]),
    ] {
        near(pixel(rgba, 2560, x, y), expected, 1);
    }
}

fn check_original_detail(rgba: &[u8]) {
    near(pixel(rgba, 2560, 2100, 900), [0, 0, 0, 255], 1);
    near(pixel(rgba, 2560, 2101, 900), [255, 255, 255, 255], 1);
}
