//! Behaviors, path timing and perspective use the same scene in preview and export.

use ct_engine::composition::{build_scene, placement, scale_scene};
use ct_engine::scene_cache::SceneCache;
use ct_model::behavior::{Behavior, BehaviorKind, BehaviorPhase};
use ct_model::motion::{CornerPin, MotionPath};
use ct_model::{Clip, ClipSource, Easing, Project, Time};

fn s(value: f64) -> Time {
    Time::from_seconds(value)
}

fn fixture() -> Project {
    let mut p = Project::default();
    p.settings.canvas = [100, 100];
    p.timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                s(4.0),
                ClipSource::Color([255, 0, 0, 255]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    p
}

#[test]
fn motion_and_behavior_are_composed_in_canvas_units() {
    let mut p = fixture();
    let clip = &mut p.timeline.tracks[0].clips[0];
    let mut path = MotionPath::new(vec![[0.0, 0.0], [40.0, 20.0]], s(4.0));
    path.set_easing(Easing::Linear);
    clip.transform.motion_path = Some(path);
    clip.transform.behaviors.push(Behavior::new(
        BehaviorKind::Fade,
        BehaviorPhase::Entry,
        s(4.0),
    ));
    let place = placement(&p, &p.timeline.tracks[0].clips[0], 0, s(2.0)).unwrap();
    assert_eq!(place.full_transform.apply(0.5, 0.5), [70.0, 60.0]);
    assert_eq!(place.opacity, 1.0);
    assert_eq!(
        placement(&p, &p.timeline.tracks[0].clips[0], 0, Time::ZERO)
            .unwrap()
            .opacity,
        0.0
    );
}

#[test]
fn perspective_renders_a_trapezoid_and_scales_identically() {
    let Ok(gpu) = ct_render::headless_device() else {
        return;
    };
    let mut p = fixture();
    let mut pin = CornerPin::default();
    pin.points[0].value = [0.2, 0.0];
    pin.points[1].value = [0.8, 0.0];
    p.timeline.tracks[0].clips[0].transform.corner_pin = Some(pin);
    let scene = build_scene(&p, s(1.0), 1.0, &mut SceneCache::new(), |_| None);
    assert!(matches!(
        scene.layers[0].content,
        ct_render::LayerContent::Composition(_)
    ));
    let mut compositor = ct_render::Compositor::new(&gpu.device, &gpu.queue);
    let target = ct_render::RenderTarget::new(&gpu.device, [100, 100]);
    compositor.render(&scene, &target);
    let pixels = target.read_rgba(&gpu.device, &gpu.queue);
    let px = |x: usize, y: usize| &pixels[(y * 100 + x) * 4..(y * 100 + x) * 4 + 4];
    assert_eq!(px(4, 4), [0, 0, 0, 255]);
    assert_eq!(px(50, 4), [255, 0, 0, 255]);
    assert_eq!(px(4, 95), [255, 0, 0, 255]);
    let scaled = scale_scene(scene, [200, 200]);
    let big = ct_render::RenderTarget::new(&gpu.device, [200, 200]);
    compositor.render(&scaled, &big);
    let big_pixels = big.read_rgba(&gpu.device, &gpu.queue);
    for (x, y) in [(4, 4), (50, 4), (4, 95)] {
        assert_eq!(
            px(x, y),
            &big_pixels[(y * 2 * 200 + x * 2) * 4..(y * 2 * 200 + x * 2) * 4 + 4]
        );
    }
}

#[test]
fn corner_pin_keeps_source_pixels_that_begin_outside_the_canvas() {
    let Ok(gpu) = ct_render::headless_device() else {
        return;
    };
    let mut p = fixture();
    let clip = &mut p.timeline.tracks[0].clips[0];
    clip.transform.scale.value = 2.0;
    let mut pin = CornerPin::default();
    for point in &mut pin.points {
        point.value = point.value.map(|v| 0.25 + v * 0.5);
    }
    clip.transform.corner_pin = Some(pin);
    let scene = build_scene(&p, s(1.0), 1.0, &mut SceneCache::new(), |_| None);
    let mut compositor = ct_render::Compositor::new(&gpu.device, &gpu.queue);
    let target = ct_render::RenderTarget::new(&gpu.device, [100, 100]);
    compositor.render(&scene, &target);
    let pixels = target.read_rgba(&gpu.device, &gpu.queue);
    for (x, y) in [(5, 5), (95, 5), (5, 95), (95, 95)] {
        assert_eq!(
            &pixels[(y * 100 + x) * 4..(y * 100 + x) * 4 + 4],
            &[255, 0, 0, 255]
        );
    }
}

#[test]
fn encoded_motion_frame_matches_the_preview_scene() {
    use ct_engine::export::{ExportJob, ExportKind, export, render_frame};
    use ct_model::FrameRate;
    use std::sync::atomic::AtomicBool;
    let gpu = ct_render::headless_device().unwrap();
    let mut p = fixture();
    let clip = &mut p.timeline.tracks[0].clips[0];
    clip.transform.scale.value = 0.5;
    clip.transform.motion_path = Some(MotionPath::new(vec![[-10.0, 0.0], [15.0, 10.0]], s(2.0)));
    clip.transform.behaviors.push(Behavior::new(
        BehaviorKind::Pulse,
        BehaviorPhase::During,
        s(2.0),
    ));
    let mut pin = CornerPin::default();
    pin.points[0].value = [0.2, 0.0];
    pin.points[1].value = [0.8, 0.0];
    clip.transform.corner_pin = Some(pin);
    let path = std::env::temp_dir().join(format!("ct-motion-export-{}.mkv", std::process::id()));
    let job = ExportJob {
        mux: ct_media::MuxOptions {
            container: ct_media::Container::Matroska,
            fast_start: false,
        },
        fit: Default::default(),
        captions: Default::default(),
        path: path.clone(),
        range: (Time::ZERO, s(2.0)),
        size: [100, 100],
        frame_rate: FrameRate::new(2, 1),
        kind: ExportKind::Video {
            passes: Default::default(),
            software_fallback: None,
            encoder: "ffv1".into(),
            rate: ct_media::RateControl::Quality(0),
            preset: None,
            keyframe_interval: None,
            audio: None,
        },
        chapters: true,
        mark_synthetic: true,
    };
    export(&p, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
    let expected = render_frame(&p, s(1.0), [100, 100], Some(&gpu)).unwrap();
    let mut decoder = ct_media::VideoDecoder::open(&path, None).unwrap();
    let frame = decoder.frame_at(s(1.0)).unwrap().unwrap();
    let error: f64 = expected
        .iter()
        .zip(&frame.rgba)
        .map(|(a, b)| (f64::from(*a) - f64::from(*b)).abs())
        .sum::<f64>()
        / expected.len() as f64;
    assert!(error < 2.0, "mean preview/export pixel difference: {error}");
    drop(decoder);
    std::fs::remove_file(path).unwrap();
}
