use ct_engine::{
    composition::{build_scene, scale_scene},
    scene_cache::SceneCache,
};
use ct_model::{
    Clip, ClipSource, Project, Time,
    matte::{Matte, MatteMode, MatteSource},
};
use ct_render::{Compositor, RenderTarget, headless_device};

#[test]
fn hidden_track_mattes_render_at_export_size() {
    let mut p = Project::default();
    p.settings.canvas = [16, 16];
    p.settings.background = [0; 4];
    let source = p.timeline.tracks[1].id;
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_seconds(1.0),
        ClipSource::Color([255, 0, 0, 255]),
        Time::ZERO,
        None,
    );
    clip.effects.matte = Some(Matte {
        source: MatteSource::Track(source),
        mode: MatteMode::Alpha,
    });
    p.timeline.insert_clip(0, clip).unwrap();
    p.timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                ClipSource::Color([255, 255, 255, 128]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    p.timeline.tracks[1].hidden = true;
    let gpu = headless_device().unwrap();
    let mut renderer = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, [32, 32]);
    let scene = build_scene(&p, Time::ZERO, 2.0, &mut SceneCache::new(), |_| None);
    renderer.render(&scale_scene(scene, [32, 32]), &target);
    let pixels = target.read_rgba(&gpu.device, &gpu.queue);
    assert!((126..=129).contains(&pixels[0]));
    assert_eq!(pixels[1], 0);
    assert!((126..=129).contains(&pixels[3]));
}

#[test]
fn media_mattes_follow_source_clock_and_seek_backwards() {
    use ct_media::{MediaWriter, RateControl, VideoSettings};
    use ct_model::{FrameRate, MediaItem, Speed};
    let path = std::env::temp_dir().join(format!("ct-matte-video-{}.mkv", std::process::id()));
    let settings = VideoSettings {
        encoder: "ffv1".into(),
        width: 16,
        height: 16,
        frame_rate: FrameRate::new(2, 1),
        rate: RateControl::Quality(0),
        keyframe_interval: None,
        preset: None,
    };
    let mut writer = MediaWriter::create(&path, Some(&settings), None, &[]).unwrap();
    for value in [0, 255] {
        let rgba: Vec<u8> = (0..256).flat_map(|_| [value, value, value, 255]).collect();
        writer.write_video(&rgba, 16, 16).unwrap();
    }
    writer.finish().unwrap();
    let mut p = Project::default();
    p.settings.canvas = [16, 16];
    p.settings.background = [0; 4];
    let id = p.new_media_id();
    p.media.push(MediaItem {
        id,
        path: path.clone(),
        name: "Mask".into(),
        info: ct_media::probe(&path).unwrap(),
        cursor: None,
        provenance: None,
    });
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_seconds(0.5),
        ClipSource::Color([255, 0, 0, 255]),
        Time::ZERO,
        None,
    );
    clip.speed = Speed::from_factor(2.0);
    clip.effects.matte = Some(Matte {
        source: MatteSource::Media(id),
        mode: MatteMode::Luma,
    });
    p.timeline.insert_clip(0, clip).unwrap();
    assert!(
        p.is_media_used(id),
        "matte-only media must survive Remove Unused"
    );
    let gpu = headless_device().unwrap();
    let mut renderer = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, [16, 16]);
    let mut cache = SceneCache::new();
    for (time, expected) in [(0.0, 0i16), (0.3, 255), (0.0, 0)] {
        let scene = build_scene(&p, Time::from_seconds(time), 1.0, &mut cache, |_| None);
        renderer.render(&scene, &target);
        let rgba = target.read_rgba(&gpu.device, &gpu.queue);
        assert!(
            (i16::from(rgba[3]) - expected).abs() < 3,
            "{time}: {}",
            rgba[3]
        );
        assert_eq!(
            renderer.cached_textures(),
            0,
            "temporary GPU surfaces must not accumulate"
        );
    }
    drop(cache);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn rotated_media_matte_uses_its_display_orientation() {
    use ct_media::{MediaWriter, RateControl, VideoSettings};
    use ct_model::{FrameRate, MediaItem};
    let path = std::env::temp_dir().join(format!("ct-matte-rotation-{}.mkv", std::process::id()));
    let settings = VideoSettings {
        encoder: "ffv1".into(),
        width: 16,
        height: 8,
        frame_rate: FrameRate::FPS_30,
        rate: RateControl::Quality(0),
        keyframe_interval: None,
        preset: None,
    };
    let mut writer = MediaWriter::create(&path, Some(&settings), None, &[]).unwrap();
    let rgba: Vec<u8> = (0..8)
        .flat_map(|_| {
            (0..16).flat_map(|x| {
                let c = if x < 8 { 255 } else { 0 };
                [c, c, c, 255]
            })
        })
        .collect();
    writer.write_video(&rgba, 16, 8).unwrap();
    writer.finish().unwrap();
    let mut project = Project::default();
    project.settings.canvas = [16, 16];
    project.settings.background = [0; 4];
    let id = project.new_media_id();
    let mut info = ct_media::probe(&path).unwrap();
    info.video[0].rotation = 90;
    project.media.push(MediaItem {
        id,
        path: path.clone(),
        name: "Rotated mask".into(),
        info,
        cursor: None,
        provenance: None,
    });
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_seconds(1.0),
        ClipSource::Color([255, 0, 0, 255]),
        Time::ZERO,
        None,
    );
    clip.effects.matte = Some(Matte {
        source: MatteSource::Media(id),
        mode: MatteMode::Luma,
    });
    project.timeline.insert_clip(0, clip).unwrap();
    let gpu = headless_device().unwrap();
    let mut renderer = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, [16, 16]);
    let mut cache = SceneCache::new();
    let first = build_scene(&project, Time::ZERO, 1.0, &mut cache, |_| None);
    renderer.render(&first, &target);
    let pixels = target.read_rgba(&gpu.device, &gpu.queue);
    assert!(
        pixels[(3 * 16 + 8) * 4 + 3] > 250,
        "left source half rotates to top"
    );
    assert!(
        pixels[(12 * 16 + 8) * 4 + 3] < 4,
        "right source half rotates to bottom"
    );
    assert_eq!(
        pixels[(3 * 16 + 1) * 4 + 3],
        0,
        "display width is eight pixels"
    );
    let second = build_scene(&project, Time::ZERO, 1.0, &mut cache, |_| None);
    let image = |scene: &ct_render::Scene| match &scene.layers[0].matte.as_ref().unwrap().layers[0]
        .content
    {
        ct_render::LayerContent::PremultipliedImage(image) => image.serial,
        _ => panic!("media matte"),
    };
    assert_eq!(
        image(&first),
        image(&second),
        "the same frame is neither converted nor uploaded again"
    );
    drop(cache);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn nested_hidden_mattes_keep_corner_pins_and_stop_cycles() {
    use ct_model::{Track, TrackId, motion::CornerPin};
    let mut p = Project::default();
    p.settings.canvas = [16, 16];
    p.settings.background = [0; 4];
    p.timeline.tracks.push(Track::new(TrackId(3)));
    let ids = p
        .timeline
        .tracks
        .iter()
        .map(|track| track.id)
        .collect::<Vec<_>>();
    for (track, color) in [[255, 0, 0, 255], [255, 255, 255, 128], [255, 255, 255, 128]]
        .into_iter()
        .enumerate()
    {
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_seconds(1.0),
            ClipSource::Color(color),
            Time::ZERO,
            None,
        );
        if track < 2 {
            clip.effects.matte = Some(Matte {
                source: MatteSource::Track(ids[track + 1]),
                mode: MatteMode::Alpha,
            });
        }
        if track == 2 {
            let mut pin = CornerPin::default();
            pin.points[0].value = [0.25, 0.0];
            pin.points[1].value = [0.75, 0.0];
            clip.transform.corner_pin = Some(pin);
        }
        p.timeline.insert_clip(track, clip).unwrap();
        p.timeline.tracks[track].hidden = track > 0;
    }
    let gpu = headless_device().unwrap();
    let mut renderer = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, [32, 32]);
    let scene = scale_scene(
        build_scene(&p, Time::ZERO, 2.0, &mut SceneCache::new(), |_| None),
        [32, 32],
    );
    renderer.render(&scene, &target);
    let pixels = target.read_rgba(&gpu.device, &gpu.queue);
    assert_eq!(pixels[(2 * 32 + 1) * 4 + 3], 0);
    assert!((62..=66).contains(&pixels[(16 * 32 + 16) * 4 + 3]));
    p.timeline.tracks[2].clips[0].effects.matte = Some(Matte {
        source: MatteSource::Track(ids[0]),
        mode: MatteMode::Alpha,
    });
    let scene = scale_scene(
        build_scene(&p, Time::ZERO, 2.0, &mut SceneCache::new(), |_| None),
        [32, 32],
    );
    renderer.render(&scene, &target);
    let pixels = target.read_rgba(&gpu.device, &gpu.queue);
    assert!(
        pixels.iter().all(|v| *v == 0),
        "a cyclic alpha dependency has no source coverage"
    );
    assert_eq!(renderer.cached_textures(), 0);
}

#[test]
fn masked_region_effect_reads_the_backdrop_without_doubling_its_alpha() {
    use ct_model::{
        Annotation, Track, TrackId,
        annotation::{EffectKind, ShapeKind},
    };
    let gpu = headless_device().unwrap();
    let mut renderer = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, [16, 16]);
    for alpha in [128, 255] {
        for kind in [EffectKind::Highlight, EffectKind::Blur] {
            if alpha < 255 && kind == EffectKind::Blur {
                continue;
            }
            let mut p = Project::default();
            p.settings.canvas = [16, 16];
            p.settings.background = [0; 4];
            p.timeline.tracks.push(Track::new(TrackId(3)));
            p.timeline
                .insert_clip(
                    0,
                    Clip::new(
                        Time::ZERO,
                        Time::from_seconds(1.0),
                        ClipSource::Color([0, 0, 255, alpha]),
                        Time::ZERO,
                        None,
                    ),
                )
                .unwrap();
            let mut annotation = Annotation::effect(kind);
            annotation.size = [16.0, 16.0];
            if let ct_model::annotation::AnnotationKind::Effect(effect) = &mut annotation.kind {
                effect.amount = if kind == EffectKind::Highlight {
                    1.0
                } else {
                    2.0
                };
                effect.feather = 0.0;
            }
            annotation.style.fill = Some([255, 255, 0, 255]);
            let mut clip = Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            );
            clip.effects.matte = Some(Matte {
                source: MatteSource::Track(p.timeline.tracks[2].id),
                mode: MatteMode::Alpha,
            });
            p.timeline.insert_clip(1, clip).unwrap();
            let mut mask = Annotation::shape(ShapeKind::Rectangle, [255; 4]);
            mask.size = [8.0, 16.0];
            let mut mask = Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                ClipSource::Annotation(Box::new(mask)),
                Time::ZERO,
                None,
            );
            mask.transform.position.value = [-4.0, 0.0];
            p.timeline.insert_clip(2, mask).unwrap();
            p.timeline.tracks[2].hidden = true;
            let scene = build_scene(&p, Time::ZERO, 1.0, &mut SceneCache::new(), |_| None);
            renderer.render(&scene, &target);
            let pixels = target.read_rgba(&gpu.device, &gpu.queue);
            let left = &pixels[(8 * 16 + 3) * 4..(8 * 16 + 3) * 4 + 4];
            let right = &pixels[(8 * 16 + 12) * 4..(8 * 16 + 12) * 4 + 4];
            assert_eq!(right, [0, 0, alpha, alpha], "outside mask: {kind:?}");
            assert_eq!(left[3], alpha, "matte preserves alpha: {kind:?}");
            if kind == EffectKind::Highlight {
                assert_eq!(left[2], 0);
            } else {
                assert!((i16::from(left[2]) - i16::from(alpha)).abs() < 3);
            }
            let exported =
                ct_engine::export::render_frame(&p, Time::ZERO, [16, 16], Some(&gpu)).unwrap();
            assert_eq!(exported, pixels);
        }
    }
}
