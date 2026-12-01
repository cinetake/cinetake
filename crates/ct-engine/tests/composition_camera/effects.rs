use super::*;
use ct_model::annotation::{AnnotationKind, EffectKind};
use ct_model::matte::{Matte, MatteMode, MatteSource};

fn region(kind: EffectKind, amount: f32) -> Clip {
    let mut annotation = ct_model::Annotation::effect(kind);
    annotation.size = SIZE.map(|value| value as f32);
    if let AnnotationKind::Effect(effect) = &mut annotation.kind {
        effect.amount = amount;
        effect.feather = 0.0;
    }
    annotation.style.fill = Some([128, 255, 64, 255]);
    Clip::new(
        Time::ZERO,
        Time::from_seconds(3.0),
        ClipSource::Annotation(Box::new(annotation)),
        Time::ZERO,
        None,
    )
}

fn pixels(scene: &Scene) -> Vec<u8> {
    let gpu = headless_device().unwrap();
    let mut renderer = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, SIZE);
    renderer.render(scene, &target);
    let result = target.read_rgba(&gpu.device, &gpu.queue);
    assert_eq!(
        renderer.cached_textures(),
        0,
        "offscreen compositions release temporary GPU textures"
    );
    result
}

#[test]
fn all_matte_modes_keep_independent_source_and_receiver_camera_owners() {
    for receiver_fixed in [false, true] {
        for mode in [
            MatteMode::Alpha,
            MatteMode::AlphaInverted,
            MatteMode::Luma,
            MatteMode::LumaInverted,
        ] {
            let mut original = project(2);
            original.settings.background = [0; 4];
            let mut receiver = box_clip([255, 0, 0, 255], [64.0, 48.0], 1.0);
            receiver.effects.matte = Some(Matte {
                source: MatteSource::Track(original.timeline.tracks[1].id),
                mode,
            });
            original.timeline.insert_clip(0, receiver).unwrap();
            let color = if matches!(mode, MatteMode::Luma | MatteMode::LumaInverted) {
                [128, 128, 128, 255]
            } else {
                [255, 255, 255, 128]
            };
            original
                .timeline
                .insert_clip(1, box_clip(color, [48.0, 48.0], 0.25))
                .unwrap();
            original.timeline.tracks[1].hidden = true;
            let fixed = if receiver_fixed { 0 } else { 1 };
            let project = with_camera(&original, camera_json([0.375, 0.5], 0.5), &[fixed]);
            let scene = build_scene(&project, Time::ZERO, 1.0, &mut SceneCache::new(), |_| None);
            let rgba = pixels(&scene);
            let inverse = matches!(mode, MatteMode::AlphaInverted | MatteMode::LumaInverted);
            for x in [16, 40, 56, 80, 104] {
                let inside = if receiver_fixed {
                    (32..96).contains(&x)
                } else {
                    (32..64).contains(&x)
                };
                let expected = if inside {
                    if inverse { 127 } else { 128 }
                } else if inverse {
                    255
                } else {
                    0
                };
                let at = ((48 * SIZE[0] + x) * 4) as usize;
                assert!(
                    (i16::from(rgba[at]) - expected).abs() <= 1,
                    "{mode:?}, receiver fixed={receiver_fixed}, x={x}: {:?}, expected {expected}",
                    &rgba[at..at + 4]
                );
                assert_eq!(rgba[at + 1], 0);
                assert_eq!(rgba[at + 2], 0);
                assert_eq!(rgba[at], rgba[at + 3]);
            }
        }
    }
}

#[test]
fn masked_highlight_samples_the_real_mixed_owner_backdrop() {
    let mut original = project(4);
    original.settings.background = [80, 120, 160, 255];
    original
        .timeline
        .insert_clip(0, box_clip([240, 80, 40, 255], [48.0, 48.0], 0.25))
        .unwrap();
    original
        .timeline
        .insert_clip(1, box_clip([40, 200, 120, 255], [80.0, 48.0], 0.25))
        .unwrap();
    let mut effect = region(EffectKind::Highlight, 1.0);
    effect.effects.matte = Some(Matte {
        source: MatteSource::Track(original.timeline.tracks[3].id),
        mode: MatteMode::Alpha,
    });
    original.timeline.insert_clip(2, effect).unwrap();
    original
        .timeline
        .insert_clip(3, box_clip([255, 255, 255, 128], [64.0, 48.0], 1.0))
        .unwrap();
    original.timeline.tracks[3].hidden = true;
    // Green is fixed above the moving red; the highlight follows the camera.
    let project = with_camera(&original, camera_json([0.375, 0.5], 0.5), &[1, 3]);
    let rgba = pixels(&build_scene(
        &project,
        Time::ZERO,
        1.0,
        &mut SceneCache::new(),
        |_| None,
    ));
    for (x, before) in [
        (16, [80, 120, 160]),
        (48, [240, 80, 40]),
        (80, [40, 200, 120]),
    ] {
        let at = ((48 * SIZE[0] + x) * 4) as usize;
        for (channel, tint) in [128, 255, 64].into_iter().enumerate() {
            let expected = before[channel] as f32
                * (1.0 - 128.0 / 255.0 + 128.0 / 255.0 * tint as f32 / 255.0);
            assert!(
                (rgba[at + channel] as f32 - expected).abs() <= 1.0,
                "x={x}, channel={channel}: {}, expected {expected}",
                rgba[at + channel]
            );
        }
        assert_eq!(rgba[at + 3], 255);
    }
}

pub(super) fn gradient_project() -> (Project, ct_render::ImageData) {
    let mut original = project(2);
    let media = original.new_media_id();
    original.media.push(ct_model::MediaItem {
        id: media,
        path: "synthetic-camera-gradient.mkv".into(),
        name: "Synthetic gradient".into(),
        cursor: None,
        info: ct_model::MediaInfo {
            duration: Time::from_seconds(3.0),
            container: "matroska".into(),
            audio: vec![],
            file_size: 0,
            is_still_image: false,
            video: vec![ct_model::VideoStreamInfo {
                index: 0,
                width: SIZE[0],
                height: SIZE[1],
                frame_rate: None,
                codec: "ffv1".into(),
                pixel_format: "rgba".into(),
                rotation: 0,
                bit_rate: None,
                title: None,
            }],
        },
        provenance: None,
    });
    original
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(3.0),
                ClipSource::Media {
                    media,
                    video_stream: Some(0),
                    audio_stream: None,
                },
                Time::ZERO,
                Some(Time::from_seconds(3.0)),
            ),
        )
        .unwrap();
    let image = ct_render::ImageData {
        key: 501,
        serial: ct_render::ImageData::next_serial(),
        width: SIZE[0],
        height: SIZE[1],
        rgba: std::sync::Arc::new(
            (0..SIZE[1])
                .flat_map(|_| (0..SIZE[0]).flat_map(|x| [(x * 2) as u8, 0, 0, 255]))
                .collect(),
        ),
    };
    (original, image)
}

#[test]
fn pixelation_grid_moves_with_owner_over_a_fixed_source() {
    let (mut original, image) = gradient_project();
    original
        .timeline
        .insert_clip(1, region(EffectKind::Pixelate, 8.0))
        .unwrap();
    let project = with_camera(&original, camera_json([0.4, 0.5], 0.5), &[0]);
    let scene = build_scene(&project, Time::ZERO, 1.0, &mut SceneCache::new(), |_| {
        Some(image.clone())
    });
    let gpu = headless_device().unwrap();
    let mut renderer = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, SIZE);
    renderer.render(&scene, &target);
    let rgba = target.read_rgba(&gpu.device, &gpu.queue);
    // Logical 8px cells become 16px, translated by (64 - .4*128*2) = -38.4.
    // An exact linear gradient's four bilinear samples average to its cell center.
    for x in [10, 20, 30, 50, 90] {
        let origin = (((x as f32 + 0.5) + 38.4) / 16.0).floor() * 16.0 - 38.4;
        let expected = (origin + 8.0 - 0.5) * 2.0;
        let actual = rgba[((48 * SIZE[0] + x) * 4) as usize] as f32;
        assert!(
            (actual - expected).abs() <= 1.0,
            "x={x}: {actual}, logical grid reference {expected}"
        );
    }
}

#[test]
fn whole_picture_transitions_corner_pin_and_masked_blur_share_the_camera_view() {
    let mut differences = Vec::new();
    for (pin_enabled, iris, blur) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (true, true, false),
        (false, false, true),
        (true, true, true),
    ] {
        let mut original = project(3);
        original
            .timeline
            .insert_clip(0, box_clip(GREEN, [48.0, 48.0], 0.5))
            .unwrap();
        let mut effect = region(EffectKind::Blur, 3.0);
        effect.effects.matte = Some(Matte {
            source: MatteSource::Track(original.timeline.tracks[2].id),
            mode: MatteMode::Alpha,
        });
        original.timeline.insert_clip(1, effect).unwrap();
        original.timeline.tracks[1].hidden = !blur;
        original
            .timeline
            .insert_clip(2, box_clip([255; 4], [48.0, 48.0], 0.5))
            .unwrap();
        original.timeline.tracks[2].hidden = true;
        let mut pin = ct_model::motion::CornerPin::default();
        pin.points[0].value = [0.125, 0.0];
        pin.points[1].value = [0.875, 0.0];
        original.timeline.tracks[0].clips[0].transform.corner_pin = pin_enabled.then_some(pin);
        original.timeline.tracks[0].clips[0].transitions.start = iris.then(|| {
            serde_json::from_value(json!({"kind":"Iris","duration":Time::from_seconds(1.0)}))
                .unwrap()
        });
        let project = with_camera(&original, camera_json([0.375, 0.5], 0.5), &[]);
        let gpu = headless_device().unwrap();
        let mut renderer = Compositor::new(&gpu.device, &gpu.queue);
        let full_target = RenderTarget::new(&gpu.device, [256, 192]);
        let target = RenderTarget::new(&gpu.device, SIZE);
        for at in [0.25, 0.5, 0.75] {
            let mut maximum = 0;
            let mut changed = 0;
            let at = Time::from_seconds(at);
            let reference = ct_engine::composition::scale_scene(
                build_scene(&original, at, 2.0, &mut SceneCache::new(), |_| None),
                [256, 192],
            );
            renderer.render(&reference, &full_target);
            let full = full_target.read_rgba(&gpu.device, &gpu.queue);
            let actual = build_scene(&project, at, 1.0, &mut SceneCache::new(), |_| None);
            renderer.render(&actual, &target);
            let actual = target.read_rgba(&gpu.device, &gpu.queue);
            // Independent complete-picture reference: render at 2x, then crop the
            // viewport [16,24]..[80,72] instead of applying production camera helpers.
            for y in 0..SIZE[1] {
                for x in 0..SIZE[0] {
                    let a = ((y * SIZE[0] + x) * 4) as usize;
                    let b = (((y + 48) * 256 + x + 32) * 4) as usize;
                    for channel in 0..4 {
                        let difference = actual[a + channel].abs_diff(full[b + channel]);
                        maximum = maximum.max(difference);
                        changed += usize::from(difference > 1);
                    }
                }
            }
            if changed > 0 {
                differences.push(format!("pin={pin_enabled},iris={iris},blur={blur},t={at:?}: max={maximum}, channels differing by >1={changed}"));
            }
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn unmasked_blur_keeps_source_pixels_outside_the_camera_viewport() {
    let mut original = project(2);
    original
        .timeline
        .insert_clip(0, box_clip(GREEN, [64.0, 48.0], 0.5))
        .unwrap();
    original
        .timeline
        .insert_clip(1, region(EffectKind::Blur, 6.0))
        .unwrap();
    let camera = with_camera(&original, camera_json([0.5, 0.5], 0.5), &[]);
    let gpu = headless_device().unwrap();
    let mut renderer = Compositor::new(&gpu.device, &gpu.queue);
    let full_target = RenderTarget::new(&gpu.device, [256, 192]);
    let target = RenderTarget::new(&gpu.device, SIZE);
    let full = ct_engine::composition::scale_scene(
        build_scene(&original, Time::ZERO, 2.0, &mut SceneCache::new(), |_| None),
        [256, 192],
    );
    renderer.render(&full, &full_target);
    let reference = full_target.read_rgba(&gpu.device, &gpu.queue);
    renderer.render(
        &build_scene(&camera, Time::ZERO, 1.0, &mut SceneCache::new(), |_| None),
        &target,
    );
    let actual = target.read_rgba(&gpu.device, &gpu.queue);
    let mut maximum = 0;
    for y in 0..SIZE[1] {
        for x in 0..SIZE[0] {
            for channel in 0..4 {
                let a = ((y * SIZE[0] + x) * 4) as usize + channel;
                let b = (((y + 48) * 256 + x + 64) * 4) as usize + channel;
                maximum = maximum.max(actual[a].abs_diff(reference[b]));
            }
        }
    }
    assert!(
        maximum <= 1,
        "unmasked camera blur must preserve offviewport context; max difference={maximum}"
    );
}
