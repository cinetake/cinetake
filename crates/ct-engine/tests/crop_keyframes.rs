//! Animated crop must reach decorations, nested compositions and the encoded file.
use ct_engine::composition::placement;
use ct_engine::export::{ExportJob, ExportKind, export, render_frame};
use ct_model::effects::{Border, DeviceFrame, DeviceKind, RoundedCorners};
use ct_model::{Animatable, Clip, ClipId, ClipSource, Easing, FrameRate, Project, Time};
use std::sync::atomic::AtomicBool;

fn s(value: f64) -> Time {
    Time::from_seconds(value)
}

fn clip_mut(project: &mut Project, id: ClipId) -> &mut Clip {
    let at = project.timeline.find(id).unwrap();
    &mut project.timeline.tracks[at.track].clips[at.index]
}

fn animate(clip: &mut Clip, end: [f32; 4]) {
    clip.transform.crop.set_at(Time::ZERO, [0.0; 4], true);
    clip.transform.crop.set_at(s(2.0), end, true);
    clip.transform.crop.keyframes[0].easing = Easing::Linear;
}

fn project() -> (Project, ClipId) {
    let mut project = Project::default();
    project.settings.canvas = [160, 120];
    project.settings.background = [10, 15, 20, 255];
    let mut clip = Clip::new(
        Time::ZERO,
        s(2.0),
        ClipSource::Color([30, 160, 225, 255]),
        Time::ZERO,
        None,
    );
    animate(&mut clip, [0.4, 0.1, 0.1, 0.2]);
    let id = project.timeline.insert_clip(0, clip).unwrap();
    (project, id)
}

#[test]
fn sampled_crop_combines_with_wipe_in_remaining_picture_coordinates() {
    let (mut project, id) = project();
    // Deserializing also pins compatibility with transitions saved before optional easing.
    clip_mut(&mut project, id).transitions.start = Some(
        serde_json::from_value(serde_json::json!({
            "kind": {"Wipe": "Right"}, "duration": s(2.0)
        }))
        .unwrap(),
    );
    for at in [0.25, 0.75, 1.25, 1.75] {
        let clip = project.timeline.clip(id).unwrap();
        let own = clip.transform.crop.at(s(at));
        let animated = placement(&project, clip, 0, s(at)).unwrap();
        assert_eq!(animated.own_crop, own);
        let mut reference = project.clone();
        clip_mut(&mut reference, id).transform.crop = Animatable::constant(own);
        assert_eq!(
            animated,
            placement(&reference, reference.timeline.clip(id).unwrap(), 0, s(at)).unwrap()
        );
        assert!(animated.crop[0] + animated.crop[2] >= own[0] + own[2]);
    }
}

#[test]
fn continuously_cropped_device_frames_keep_a_bounded_raster_cache() {
    let (mut project, id) = project();
    clip_mut(&mut project, id).effects.device_frame = Some(DeviceFrame {
        kind: DeviceKind::Phone,
        light: false,
    });
    let mut cache = ct_engine::scene_cache::SceneCache::new();
    for frame in 0..120 {
        let scene = ct_engine::composition::build_scene(
            &project,
            s(frame as f64 / 60.0),
            1.0,
            &mut cache,
            |_| None,
        );
        assert!(!scene.layers.is_empty());
        assert!(cache.device_frames.len() <= 8);
    }
}

#[test]
fn continuously_cropped_device_frames_reuse_gpu_textures() {
    let (mut project, id) = project();
    clip_mut(&mut project, id).effects.device_frame = Some(DeviceFrame {
        kind: DeviceKind::Phone,
        light: false,
    });
    let gpu = ct_render::headless_device().unwrap();
    let mut renderer = ct_render::Compositor::new(&gpu.device, &gpu.queue);
    let target = ct_render::RenderTarget::new(&gpu.device, project.settings.canvas);
    let mut cache = ct_engine::scene_cache::SceneCache::new();
    let mut images = std::collections::HashMap::new();
    for frame in 0..120 {
        let scene = ct_engine::composition::build_scene(
            &project,
            s(frame as f64 / 60.0),
            1.0,
            &mut cache,
            |_| None,
        );
        for layer in &scene.layers {
            if let ct_render::LayerContent::PremultipliedImage(image) = &layer.content {
                images.insert(image.key, image.width as usize * image.height as usize * 4);
            }
        }
        renderer.render(&scene, &target);
        let _ = target.read_rgba(&gpu.device, &gpu.queue);
    }
    let bytes: usize = images.values().sum();
    eprintln!(
        "animated crop retained {} textures / {bytes} image bytes",
        renderer.cached_textures()
    );
    assert!(
        renderer.cached_textures() <= 2,
        "animated device frames must replace, not accumulate, GPU images"
    );
}

#[test]
fn animated_frame_keys_distinguish_repeated_child_ids_and_held_scenes() {
    let (mut project, id) = project();
    clip_mut(&mut project, id).effects.device_frame = Some(DeviceFrame {
        kind: DeviceKind::Phone,
        light: false,
    });
    let child = project.timeline.clone();
    project.timeline = ct_model::Timeline::with_tracks(2);
    for index in 0..2 {
        let mut child = child.clone();
        if index == 1 {
            child.tracks[0].clips[0]
                .effects
                .device_frame
                .as_mut()
                .unwrap()
                .light = true;
            child.tracks[0].clips[0].transform.crop.keyframes[1].value = [0.1, 0.2, 0.2, 0.1];
        }
        let mut wrapper = Clip::new(
            Time::ZERO,
            s(2.0),
            ClipSource::Group(Box::new(ct_model::Group::new(child))),
            Time::ZERO,
            Some(s(2.0)),
        );
        wrapper.transform.scale.value = 0.45;
        wrapper.transform.position.value = [if index == 0 { -40.0 } else { 40.0 }, 0.0];
        project.timeline.insert_clip(index, wrapper).unwrap();
    }
    let mut cache = ct_engine::scene_cache::SceneCache::new();
    let first = ct_engine::composition::build_scene(&project, s(0.25), 1.0, &mut cache, |_| None);
    let later = ct_engine::composition::build_scene(&project, s(1.5), 1.0, &mut cache, |_| None);
    let keys: Vec<_> = first
        .layers
        .iter()
        .filter_map(|layer| {
            let ct_render::LayerContent::Composition(scene) = &layer.content else {
                return None;
            };
            scene.layers.iter().find_map(|layer| match &layer.content {
                ct_render::LayerContent::PremultipliedImage(image) => Some(image.key),
                _ => None,
            })
        })
        .collect();
    assert_eq!(keys.len(), 2);
    assert_ne!(
        keys[0], keys[1],
        "local child IDs repeat; runtime scope must distinguish their frame images"
    );
    let gpu = ct_render::headless_device().unwrap();
    let mut renderer = ct_render::Compositor::new(&gpu.device, &gpu.queue);
    let target = ct_render::RenderTarget::new(&gpu.device, project.settings.canvas);
    renderer.render(&first, &target);
    let expected = target.read_rgba(&gpu.device, &gpu.queue);
    renderer.render(&later, &target);
    assert_ne!(target.read_rgba(&gpu.device, &gpu.queue), expected);
    renderer.render(&first, &target);
    assert_eq!(
        target.read_rgba(&gpu.device, &gpu.queue),
        expected,
        "an older scene can restore its raster after key reuse"
    );
}

#[test]
fn decorations_and_group_matte_follow_crop_and_match_lossless_export_over_time() {
    let gpu = ct_render::headless_device().unwrap();
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("crop-keyframes-{}-{unique}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for framed in [false, true] {
        let (mut project, id) = project();
        let clip = clip_mut(&mut project, id);
        clip.effects.border = Some(Border {
            color: [255, 200, 0, 255],
            width: 3.0,
        });
        clip.effects.corners = Some(RoundedCorners { radius: 8.0 });
        clip.transform.scale.value = 0.7;
        if framed {
            clip.effects.device_frame = Some(DeviceFrame {
                kind: DeviceKind::Browser,
                light: false,
            });
        }
        let group = project.timeline.group_clips(&[id]).unwrap();
        let clip = clip_mut(&mut project, group);
        animate(clip, [0.1, 0.0, 0.2, 0.1]);
        clip.transform.rotation.value = 8.0;
        let mut pin = ct_model::motion::CornerPin::default();
        pin.points[1].value = [0.95, 0.05];
        clip.transform.corner_pin = Some(pin);
        let matte_id = project
            .timeline
            .insert_clip(
                2,
                Clip::new(
                    Time::ZERO,
                    s(2.0),
                    ClipSource::Color([255; 4]),
                    Time::ZERO,
                    None,
                ),
            )
            .unwrap();
        clip_mut(&mut project, matte_id).transform.crop.value = [0.0, 0.0, 0.15, 0.0];
        project.timeline.tracks[2].hidden = true;
        let track = project.timeline.tracks[2].id;
        clip_mut(&mut project, group).effects.matte = Some(ct_model::matte::Matte {
            source: ct_model::matte::MatteSource::Track(track),
            mode: ct_model::matte::MatteMode::Alpha,
        });
        let path = dir.join(format!("animated-crop-{framed}.mkv"));
        let job = ExportJob {
            path: path.clone(),
            range: (Time::ZERO, s(2.0)),
            size: [160, 120],
            frame_rate: FrameRate::new(4, 1),
            mux: ct_media::MuxOptions {
                container: ct_media::Container::Matroska,
                fast_start: false,
            },
            fit: Default::default(),
            captions: Default::default(),
            chapters: false,
            kind: ExportKind::Video {
                encoder: "ffv1".into(),
                rate: ct_media::RateControl::Quality(0),
                preset: None,
                keyframe_interval: None,
                audio: None,
                passes: Default::default(),
                software_fallback: None,
            },
            mark_synthetic: true,
        };
        // FFV1 is lossless in its negotiated pixel format (YUV420 here). Encode
        // independent preview frames through that same conversion so chroma
        // subsampling is accounted for exactly, without a loose pixel tolerance.
        let reference_path = dir.join(format!("preview-reference-{framed}.mkv"));
        let settings = ct_media::VideoSettings {
            encoder: "ffv1".into(),
            width: 160,
            height: 120,
            frame_rate: job.frame_rate,
            rate: ct_media::RateControl::Quality(0),
            preset: None,
            keyframe_interval: None,
        };
        let mut writer =
            ct_media::MediaWriter::create(&reference_path, Some(&settings), None, &[]).unwrap();
        let mut prior = None;
        for frame in 0..8 {
            let at = s(frame as f64 / 4.0);
            let preview = render_frame(&project, at, job.size, Some(&gpu)).unwrap();
            let mut reference = project.clone();
            reference.timeline.for_each_clip_mut(|clip| {
                clip.transform.crop = Animatable::constant(clip.transform.crop.at(at - clip.start));
            });
            assert_eq!(
                preview,
                render_frame(&reference, at, job.size, Some(&gpu)).unwrap(),
                "sampled decoration/matte at{at:?}"
            );
            if let Some(prior) = prior {
                assert_ne!(preview, prior, "animation changes the rendered picture");
            }
            writer.write_video(&preview, 160, 120).unwrap();
            prior = Some(preview);
        }
        writer.finish().unwrap();
        export(&project, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
        let mut decoder = ct_media::VideoDecoder::open(&path, None).unwrap();
        let mut reference = ct_media::VideoDecoder::open(&reference_path, None).unwrap();
        for frame in 0..8 {
            let at = s(frame as f64 / 4.0);
            let actual = decoder.frame_at(at).unwrap().unwrap();
            let expected = reference.frame_at(at).unwrap().unwrap();
            assert_eq!(
                actual.rgba, expected.rgba,
                "frame{frame}, framed{framed}: encoded preview/export parity"
            );
        }
        drop(decoder);
        drop(reference);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_file(reference_path).unwrap();
    }
    std::fs::remove_dir(dir).unwrap();
}
