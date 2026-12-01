//! Literal camera/owner-clock witnesses. Content is supplied once, never decoded here.
use super::*;
use ct_engine::composition::{SceneOptions, build_scene_with_options};
use ct_engine::export::{
    ExportError, ExportJob, ExportKind, OutputFit, PassMode, export, render_frame,
};
use ct_engine::scene_cache::{MotionBlurSampleFailure, SceneSampleError};
use ct_model::camera::{CameraView, CompositionCamera};
use ct_model::transition::{Direction, Transition, TransitionKind};
use std::sync::atomic::AtomicBool;

fn pan(start: i64) -> CompositionCamera {
    let mut view = Animatable::constant(CameraView {
        center: [0.5; 2],
        extent: 0.5,
    });
    for (time, x) in [(start, 17.0 / 24.0), (start + 1000, 7.0 / 24.0)] {
        view.set_at(
            ms(time),
            CameraView {
                center: [x, 0.5],
                extent: 0.5,
            },
            true,
        );
    }
    for key in &mut view.keyframes {
        key.easing = Easing::Linear;
    }
    CompositionCamera { view }
}
fn camera_project(start: i64) -> (Project, ClipId) {
    let mut p = project();
    let mut clip = moving(start);
    clip.transform.position = Animatable::constant([0.0; 2]);
    clip.transform.scale.value = 1.0 / 48.0;
    clip.effects.motion_blur.as_mut().unwrap().include_camera = true;
    let id = p.timeline.insert_clip(0, clip).unwrap();
    p.timeline.camera = Some(pan(start));
    (p, id)
}
fn first_exposure(scene: &Scene) -> &ct_render::Exposure {
    for layer in &scene.layers {
        match &layer.content {
            LayerContent::Exposure(exposure) => return exposure,
            LayerContent::Composition(child) if exposure_count(child) > 0 => {
                return first_exposure(child);
            }
            _ => {}
        }
    }
    panic!("exposure expected")
}

#[test]
fn included_camera_pan_uses_same_nine_owner_midpoints_and_active_edge_weights() {
    let (p, _) = camera_project(2000);
    let before = p.clone();
    nine_red(&pixels(&scene(&p, ms(2500))), 48, 28);
    let start = pixels(&scene(&p, ms(2000)));
    assert_eq!(
        at(&start, 16, 48),
        [142, 0, 0, 142],
        "five clamped equal weights"
    );
    for x in [32, 48, 64, 80] {
        assert_eq!(at(&start, x, 48), [28, 0, 0, 28]);
    }
    for time in [ms(1999), ms(3000)] {
        let rendered = scene(&p, time);
        assert_eq!(exposure_count(&rendered), 0);
        assert!(pixels(&rendered).iter().all(|value| *value == 0));
    }
    assert_eq!(p, before);
}

#[test]
fn disabled_zero_static_exempt_and_overview_camera_keep_the_old_picture_path() {
    let (p, id) = camera_project(2000);
    for mode in 0..6 {
        let mut p = p.clone();
        let bypass = mode == 5;
        match mode {
            0 => {
                clip_mut(&mut p, id)
                    .effects
                    .motion_blur
                    .as_mut()
                    .unwrap()
                    .include_camera = false
            }
            1 => {
                clip_mut(&mut p, id)
                    .effects
                    .motion_blur
                    .as_mut()
                    .unwrap()
                    .exposure = Time::ZERO
            }
            2 => {
                p.timeline.camera = Some(CompositionCamera {
                    view: Animatable::constant(CameraView {
                        center: [0.5; 2],
                        extent: 0.5,
                    }),
                })
            }
            3 => p.timeline.tracks[0].camera_exempt = true,
            4 => p.timeline.camera = None,
            _ => {}
        }
        let mut ordinary = p.clone();
        clip_mut(&mut ordinary, id).effects.motion_blur = None;
        let options = SceneOptions {
            bypass_current_camera: bypass,
            ..Default::default()
        };
        let baseline = build_scene_with_options(
            &ordinary,
            ms(2500),
            1.0,
            &mut SceneCache::new(),
            |_| None,
            options,
        );
        let mut cache = SceneCache::new();
        let actual = build_scene_with_options(&p, ms(2500), 1.0, &mut cache, |_| None, options);
        assert!(cache.sample_error().is_none(), "mode{mode}");
        assert_eq!(exposure_count(&actual), 0, "mode{mode}");
        assert_eq!(pixels(&actual), pixels(&baseline), "mode{mode}");
    }
}

#[test]
fn camera_and_own_motion_share_one_center_frame_opacity_and_saved_source_clock() {
    let (mut p, id) = camera_project(2000);
    let media_id = media(&mut p);
    let clip = clip_mut(&mut p, id);
    clip.source = ClipSource::Media {
        media: media_id,
        video_stream: Some(7),
        audio_stream: None,
    };
    clip.source_len = Some(ms(20_000));
    clip.source_in = ms(5000);
    clip.speed = Speed::from_factor(2.0);
    clip.transform
        .position
        .set_at(Time::ZERO, [0.0, -10.0], true);
    clip.transform.position.set_at(ms(1000), [0.0, 10.0], true);
    clip.transform.opacity.set_at(Time::ZERO, 0.0, true);
    clip.transform.opacity.set_at(ms(1000), 1.0, true);
    for key in &mut clip.transform.position.keyframes {
        key.easing = Easing::Linear;
    }
    for key in &mut clip.transform.opacity.keyframes {
        key.easing = Easing::Linear;
    }
    assert_eq!(
        source_time(&p, p.timeline.clip(id).unwrap(), ms(2500)),
        ms(6000)
    );
    let before = p.clone();
    let mut bytes = [255, 0, 0, 255].repeat((SIZE[0] * SIZE[1]) as usize);
    for y in 0..SIZE[1] {
        for x in SIZE[0] / 2..SIZE[0] {
            let at = ((y * SIZE[0] + x) * 4) as usize;
            bytes[at..at + 4].copy_from_slice(&[0, 0, 255, 255]);
        }
    }
    let rgba = Arc::new(bytes);
    let supplied = image(id.0, rgba.clone());
    let mut requested = Vec::new();
    let mut cache = SceneCache::new();
    let result = build_scene(&p, ms(2500), 1.0, &mut cache, |runtime| {
        requested.push(runtime);
        Some(supplied.clone())
    });
    assert!(cache.sample_error().is_none());
    assert_eq!(
        requested,
        vec![id],
        "one center picture, no temporal video sampling"
    );
    let mut found = Vec::new();
    images(&result, &mut found);
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].key, found[0].serial),
        (supplied.key, supplied.serial)
    );
    assert!(Arc::ptr_eq(&found[0].rgba, &rgba));
    let rendered = pixels(&result);
    for (index, x) in CENTERS.into_iter().enumerate() {
        let y = 32 + index as u32 * 4;
        assert_eq!(
            at(&rendered, x - 2, y),
            [14, 0, 0, 14],
            "center opacity at sample{index}"
        );
        assert_eq!(at(&rendered, x + 2, y), [0, 0, 14, 14]);
    }
    assert_eq!(p, before);
}

#[test]
fn camera_zoom_sets_bounded_peak_raster_demand_and_nested_clocks_remain_local() {
    let (mut p, id) = camera_project(2000);
    clip_mut(&mut p, id).transform.scale.value = 1.0 / 24.0;
    let camera = p.timeline.camera.as_mut().unwrap();
    camera.view = Animatable::constant(CameraView {
        center: [0.5; 2],
        extent: 0.5,
    });
    for tenth in 0..=10 {
        camera.view.set_at(
            ms(2000 + tenth * 100),
            CameraView {
                center: [0.5; 2],
                extent: if tenth % 2 == 1 { 0.5 } else { 0.25 },
            },
            true,
        );
    }
    for key in &mut camera.view.keyframes {
        key.easing = Easing::Hold;
    }
    let actual = scene(&p, ms(2500));
    let rendered = pixels(&actual);
    assert_eq!(at(&rendered, 96, 48), [255, 0, 0, 255]);
    assert_eq!(at(&rendered, 102, 48), [255, 0, 0, 255]);
    assert_eq!(
        at(&rendered, 110, 48),
        [113, 0, 0, 113],
        "four of nine 4x camera samples cover this point"
    );
    assert_eq!(at(&rendered, 116, 48), [0; 4]);
    let exposure = first_exposure(&actual);
    assert!(
        exposure.source.size[0] >= 33,
        "196px neutral support needs peak4/24 demand, not center2/24: {:?}",
        exposure.source.size
    );
    let mut cache = SceneCache::new();
    cache.set_max_texture_dimension(16);
    let capped = build_scene(&p, ms(2500), 1.0, &mut cache, |_| None);
    let exposure = first_exposure(&capped);
    assert!(
        exposure
            .source
            .size
            .into_iter()
            .chain(exposure.size)
            .all(|v| v > 0 && v <= 16)
    );

    let expected = pixels(&scene(&camera_project(2000).0, ms(2500)));
    for (speed, source_in, times) in [
        (Speed::from_factor(2.0), ms(200), [ms(3250), ms(3250)]),
        (Speed::STILL, ms(700), [ms(3000), ms(3400)]),
    ] {
        let child = camera_project(200).0.timeline;
        let mut outer = project();
        let mut wrapper = Clip::new(
            ms(3000),
            ms(500),
            ClipSource::Group(Box::new(Group::new(child))),
            source_in,
            Some(ms(1200)),
        );
        wrapper.speed = speed;
        outer.timeline.insert_clip(0, wrapper).unwrap();
        outer.timeline.validate().unwrap();
        for time in times {
            assert_eq!(
                pixels(&scene(&outer, time)),
                expected,
                "child-own camera clock at {time:?}, {speed:?}"
            );
        }
    }
}

#[test]
fn camera_projection_refusals_are_latched_nested_and_never_publish_a_sharp_export() {
    let (mut p, id) = camera_project(2000);
    p.timeline.camera.as_mut().unwrap().view.keyframes[0]
        .value
        .extent = f32::NAN;
    let mut cache = SceneCache::new();
    let raw = build_scene(&p, ms(2500), 1.0, &mut cache, |_| None);
    assert!(raw.layers.is_empty());
    assert!(
        matches!(cache.sample_error(),Some(SceneSampleError::MotionBlur(error)) if error.reason==MotionBlurSampleFailure::InvalidCamera)
    );
    assert!(
        cache.lottie_sample_error().is_none(),
        "do not fabricate Lottie/source-frame errors"
    );
    clip_mut(&mut p, id)
        .effects
        .motion_blur
        .as_mut()
        .unwrap()
        .exposure = Time::ZERO;
    build_scene(&p, ms(2500), 1.0, &mut cache, |_| None);
    assert!(
        cache.sample_error().is_none(),
        "zero exposure retains old camera fallback"
    );

    let (mut p, id) = camera_project(2000);
    clip_mut(&mut p, id).transitions.start = Some(Transition {
        kind: TransitionKind::PageFlip(Direction::Left),
        duration: ms(1000),
        easing: Some(Easing::Linear),
    });
    let before = p.clone();
    build_scene(&p, ms(2500), 1.0, &mut cache, |_| None);
    assert!(
        matches!(cache.sample_error(),Some(SceneSampleError::MotionBlur(error)) if error.reason==MotionBlurSampleFailure::UnsupportedPictureTransition)
    );
    let gpu = ct_render::headless_device().expect("GPU or software adapter");
    assert!(
        matches!(render_frame(&p,ms(2500),SIZE,Some(&gpu)),Err(ExportError::MotionBlurSample(error)) if error.reason==MotionBlurSampleFailure::UnsupportedPictureTransition)
    );
    let mut outer = project();
    outer
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                ms(3000),
                ClipSource::Group(Box::new(Group::new(p.timeline.clone()))),
                Time::ZERO,
                Some(ms(3000)),
            ),
        )
        .unwrap();
    build_scene(&outer, ms(2500), 1.0, &mut cache, |_| None);
    assert!(
        matches!(cache.sample_error(),Some(SceneSampleError::MotionBlur(error)) if error.reason==MotionBlurSampleFailure::UnsupportedPictureTransition),
        "visited child failure propagates"
    );
    let root = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(&root).unwrap();
    let directory = root.join(format!(
        "camera-blur-refusal-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&directory).unwrap();
    let destination = directory.join("protected.mkv");
    std::fs::write(&destination, b"retained camera-blur destination").unwrap();
    let job = ExportJob {
        path: destination.clone(),
        range: (ms(2500), ms(2600)),
        size: SIZE,
        frame_rate: FrameRate::new(10, 1),
        mux: ct_media::MuxOptions {
            container: ct_media::Container::Matroska,
            fast_start: false,
        },
        fit: OutputFit::Contain,
        captions: Default::default(),
        chapters: false,
        kind: ExportKind::Video {
            encoder: "libx264".into(),
            rate: ct_media::RateControl::Quality(0),
            preset: Some("veryfast".into()),
            keyframe_interval: Some(10),
            audio: None,
            passes: PassMode::Single,
            software_fallback: None,
        },
        mark_synthetic: true,
    };
    let result = export(&p, &job, Some(&gpu), &AtomicBool::new(false), |_| {});
    assert!(
        matches!(result,Err(ExportError::MotionBlurSample(error)) if error.reason==MotionBlurSampleFailure::UnsupportedPictureTransition),
        "{result:?}"
    );
    assert_eq!(
        std::fs::read(&destination).unwrap(),
        b"retained camera-blur destination"
    );
    assert_eq!(p, before);
    clip_mut(&mut p, id)
        .effects
        .motion_blur
        .as_mut()
        .unwrap()
        .include_camera = false;
    build_scene(&p, ms(2500), 1.0, &mut cache, |_| None);
    assert!(
        cache.sample_error().is_none(),
        "new scene clears refusal and false retains legacy transition behavior"
    );
}
