//! Embedded Lottie is sampled on its source-frame grid, independently of output FPS.
use std::sync::Arc;

use ct_engine::{composition::build_scene, export::render_frame, scene_cache::SceneCache};
use ct_model::{
    Clip, ClipSource, FrameRate, Project, Time,
    lottie::{LottieArtwork, LottieEase, LottieKey, LottieLayer, LottieTrack, LottieTransform},
    svg::{SvgCommand, SvgFill, SvgPaint, SvgShape},
};
use ct_render::{Compositor, LayerContent, RenderTarget, headless_device};

#[path = "lottie_artwork/group_motion_failure.rs"]
mod group_motion_failure;

fn artwork() -> LottieArtwork {
    LottieArtwork {
        name: "Generated moving square".into(),
        viewport: [32, 24],
        frame_rate: FrameRate::new(5, 2),
        in_frame: 10,
        out_frame: 15,
        layers: vec![LottieLayer {
            in_frame: 10.0,
            out_frame: 15.0,
            opacity: LottieTrack::Static(100.0),
            paint_tracks: Vec::new(),
            paint_opacity_tracks: Vec::new(),
            opacity_groups: Vec::new(),
            transform_groups: Vec::new(),
            transform: LottieTransform {
                position: LottieTrack::Keyframes(vec![
                    LottieKey {
                        frame: 10.0,
                        value: [4.0, 8.0],
                        easing: LottieEase::Linear,
                    },
                    LottieKey {
                        frame: 12.0,
                        value: [20.0, 8.0],
                        easing: LottieEase::Linear,
                    },
                ]),
                ..Default::default()
            },
            shapes: vec![SvgShape {
                path: vec![
                    SvgCommand::Move([0.0, 0.0]),
                    SvgCommand::Line([8.0, 0.0]),
                    SvgCommand::Line([8.0, 8.0]),
                    SvgCommand::Line([0.0, 8.0]),
                    SvgCommand::Close,
                ],
                transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                fill: Some(SvgFill {
                    paint: SvgPaint {
                        original: [255, 0, 0, 255],
                        override_color: None,
                        opacity: 1.0,
                        gradient: None,
                    },
                    even_odd: false,
                }),
                stroke: None,
            }],
        }],
    }
}

#[test]
fn trimmed_lottie_source_grid_reaches_preview_and_frame_export() {
    let gpu = headless_device().expect("GPU or software adapter");
    let artwork = artwork();
    artwork.validate().unwrap();
    assert_eq!(artwork.duration(), Time::from_millis(2000));
    let mut project = Project::default();
    project.settings.canvas = [32, 24];
    project.settings.background = [0; 4];
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::from_millis(1000),
                Time::from_millis(1600),
                ClipSource::Lottie(Arc::new(artwork)),
                Time::from_millis(400),
                Some(Time::from_millis(2000)),
            ),
        )
        .unwrap();

    let mut cache = SceneCache::new();
    cache.set_max_texture_dimension(gpu.device.limits().max_texture_dimension_2d);
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, [32, 24]);
    let mut first = None;
    // 5/2 fps gives 400 ms per source frame. Source offset 400 ms plus ip=10
    // starts at frame 11: linearly evaluated x=12. Half a source frame later
    // still samples frame 11. The exact next boundary samples frame 12, x=20.
    for (at, red_columns) in [
        (Time::from_millis(1000), [true, true, false, false]),
        (Time::from_millis(1200), [true, true, false, false]),
        (
            Time::from_millis(1400) - Time::from_ticks(1),
            [true, true, false, false],
        ),
        (Time::from_millis(1400), [false, false, true, true]),
        // Rewind through the same cache/compositor after the changed frame.
        (Time::from_millis(1000), [true, true, false, false]),
    ] {
        let scene = build_scene(&project, at, 1.0, &mut cache, |_| {
            panic!("embedded Lottie must not demand a decoded media frame")
        });
        assert_eq!(scene.layers.len(), 1);
        assert!(matches!(
            scene.layers[0].content,
            LayerContent::PremultipliedImage(_)
        ));
        compositor.render(&scene, &target);
        let pixels = target.read_rgba(&gpu.device, &gpu.queue);
        assert_eq!(pixels.len(), 32 * 24 * 4);
        for (x, red) in [14usize, 18, 22, 26].into_iter().zip(red_columns) {
            let offset = (12 * 32 + x) * 4;
            let expected = if red { [255, 0, 0, 255] } else { [0; 4] };
            assert_eq!(&pixels[offset..offset + 4], &expected, "x={x}, t={at:?}");
        }
        for (x, y) in [(2usize, 12usize), (24, 2), (24, 20)] {
            let offset = (y * 32 + x) * 4;
            assert_eq!(&pixels[offset..offset + 4], &[0; 4], "transparent margin");
        }
        assert_eq!(
            pixels,
            render_frame(&project, at, [32, 24], Some(&gpu)).unwrap(),
            "shared preview and actual frame-export bytes at {at:?}"
        );
        if at < Time::from_millis(1400) {
            if let Some(expected) = &first {
                assert_eq!(&pixels, expected, "fractional frame hold and rewind");
            } else {
                first = Some(pixels);
            }
        } else {
            assert_ne!(
                Some(&pixels),
                first.as_ref(),
                "the source-frame boundary moves the square"
            );
        }
    }
}

#[test]
fn layer_opacity_follows_trim_speed_and_rewind_in_preview_and_frame_export() {
    let gpu = headless_device().expect("GPU or software adapter");
    let mut artwork = artwork();
    artwork.layers[0].opacity = LottieTrack::Keyframes(vec![
        LottieKey {
            frame: 10.0,
            value: 0.0,
            easing: LottieEase::Linear,
        },
        LottieKey {
            frame: 12.0,
            value: 100.0,
            easing: LottieEase::Hold,
        },
    ]);
    let mut clip = Clip::new(
        Time::from_millis(1000),
        Time::from_millis(800),
        ClipSource::Lottie(Arc::new(artwork)),
        Time::from_millis(400),
        Some(Time::from_millis(2000)),
    );
    clip.speed = ct_model::Speed::from_factor(2.0);
    let mut project = Project::default();
    project.settings.canvas = [32, 24];
    project.settings.background = [0; 4];
    project.timeline.insert_clip(0, clip).unwrap();
    assert_eq!(project.required_version(), 24);
    let mut cache = SceneCache::new();
    cache.set_max_texture_dimension(gpu.device.limits().max_texture_dimension_2d);
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, [32, 24]);
    for (at, half) in [
        (Time::from_millis(1000), true),
        (Time::from_millis(1200) - Time::from_ticks(1), true),
        (Time::from_millis(1200), false),
        (Time::from_millis(1000), true),
    ] {
        // Source frame 11 is half-opacity at x=12, then frame12 is opaque at x=20.
        // At2x the source boundary is exactly timeline1.2s, not1.4s.
        let scene = build_scene(&project, at, 1.0, &mut cache, |_| {
            panic!("embedded artwork")
        });
        compositor.render(&scene, &target);
        let pixels = target.read_rgba(&gpu.device, &gpu.queue);
        for (x, expected) in if half {
            [(14, [128, 0, 0, 128]), (24, [0; 4])]
        } else {
            [(14, [0; 4]), (24, [255, 0, 0, 255])]
        } {
            let at_pixel = (12 * 32 + x) * 4;
            assert!(
                pixels[at_pixel..at_pixel + 4]
                    .iter()
                    .zip(expected)
                    .all(|(a, b)| a.abs_diff(b) <= 1),
                "t={at:?}, x={x}"
            );
        }
        assert_eq!(
            pixels,
            render_frame(&project, at, [32, 24], Some(&gpu)).unwrap()
        );
    }
}
