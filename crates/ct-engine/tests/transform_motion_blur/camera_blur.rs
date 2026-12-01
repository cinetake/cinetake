//! Independent ordinary center-picture references; no production sample-time oracle.
use super::*;
use ct_engine::composition::{SceneOptions, build_scene_with_options};
use ct_engine::scene_cache::{MotionBlurSampleFailure, SceneSampleError};
use ct_model::camera::{CameraView, CompositionCamera};
use ct_model::effects::DropShadow;
use ct_model::transition::{Direction, Transition, TransitionKind};

fn fixture() -> (Project, ClipId) {
    let mut p = project();
    let mut clip = moving(2000);
    clip.transform.position = Animatable::constant([8.0, -4.0]);
    clip.transform.scale = Animatable::constant(0.25);
    clip.transform.rotation = Animatable::constant(90.0);
    clip.effects.motion_blur.as_mut().unwrap().include_camera = true;
    clip.effects.shadow = Some(DropShadow {
        color: [0, 0, 255, 255],
        offset: [0.0, 48.0],
        blur: 0.0,
    });
    clip.transitions.start = Some(Transition {
        kind: TransitionKind::Blur,
        duration: ms(1000),
        easing: Some(Easing::Linear),
    });
    let id = p.timeline.insert_clip(0, clip).unwrap();
    let mut view = Animatable::constant(CameraView {
        center: [0.5; 2],
        extent: 0.5,
    });
    for (time, x) in [(2000, 17.0 / 24.0), (3000, 7.0 / 24.0)] {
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
    p.timeline.camera = Some(CompositionCamera { view });
    (p, id)
}

#[test]
fn camera_blur_static_pose_matches_nine_ordinary_center_post_pictures() {
    let (p, id) = fixture();
    let before = p.clone();
    let mut cache = SceneCache::new();
    let actual = build_scene(&p, ms(2500), 1.0, &mut cache, |_| None);
    assert!(cache.sample_error().is_none());
    assert_eq!(exposure_count(&actual), 1);
    let actual = pixels(&actual);
    let mut sums = vec![0_u32; actual.len()];
    // Authored900ms exposure gives the literal nine owner midpoints2100..2900.
    // The content, own pose, shadow and Blur transition stay at CENTER2500ms;
    // only the ordinary reference camera is replaced by each constant view.
    for time in [2100, 2200, 2300, 2400, 2500, 2600, 2700, 2800, 2900] {
        let mut ordinary = p.clone();
        clip_mut(&mut ordinary, id).effects.motion_blur = None;
        let view = p.timeline.camera.as_ref().unwrap().at(ms(time));
        ordinary.timeline.camera = Some(CompositionCamera {
            view: Animatable::constant(view),
        });
        let reference = pixels(&scene(&ordinary, ms(2500)));
        for (sum, value) in sums.iter_mut().zip(reference) {
            *sum += u32::from(value);
        }
    }
    // Fixed before execution: at most2 byte values for repeated premultiplied
    // UNORM render/average quantization; no threshold search or tuned probes.
    const MAX_BYTE_ERROR: u8 = 2;
    for (index, (actual, sum)) in actual.iter().zip(sums).enumerate() {
        let expected = (sum as f32 / 9.0).round() as u8;
        assert!(
            actual.abs_diff(expected) <= MAX_BYTE_ERROR,
            "byte{index}: actual{actual}, ordinary-nine{expected}"
        );
    }
    let mut sharp = p.clone();
    clip_mut(&mut sharp, id).effects.motion_blur = None;
    assert_ne!(
        actual,
        pixels(&scene(&sharp, ms(2500))),
        "camera trails cannot silently become the center picture"
    );
    assert_eq!(p, before);
}

#[test]
fn camera_blur_keeps_one_center_media_lookup_and_existing_post_refusals() {
    let (mut p, id) = fixture();
    let media = media(&mut p);
    let clip = clip_mut(&mut p, id);
    clip.source = ClipSource::Media {
        media,
        video_stream: Some(7),
        audio_stream: None,
    };
    clip.source_len = Some(ms(20000));
    clip.source_in = ms(5000);
    clip.speed = Speed::from_factor(2.0);
    assert_eq!(
        source_time(&p, p.timeline.clip(id).unwrap(), ms(2500)),
        ms(6000)
    );
    let before = p.clone();
    let rgba = Arc::new([240, 64, 32, 255].repeat((SIZE[0] * SIZE[1]) as usize));
    let supplied = image(id.0, rgba.clone());
    let mut calls = Vec::new();
    let mut cache = SceneCache::new();
    let result = build_scene(&p, ms(2500), 1.0, &mut cache, |runtime| {
        calls.push(runtime);
        Some(supplied.clone())
    });
    assert!(cache.sample_error().is_none());
    assert_eq!(calls, vec![id]);
    assert_eq!(exposure_count(&result), 1);
    let mut found = Vec::new();
    images(&result, &mut found);
    assert_eq!(found.len(), 1);
    assert!(Arc::ptr_eq(&found[0].rgba, &rgba));
    assert_eq!(p, before);
    for kind in [
        TransitionKind::Cube(Direction::Left),
        TransitionKind::Iris,
        TransitionKind::PageFlip(Direction::Left),
    ] {
        let mut with_transition = p.clone();
        clip_mut(&mut with_transition, id)
            .transitions
            .start
            .as_mut()
            .unwrap()
            .kind = kind;
        let scene = build_scene(&with_transition, ms(2500), 1.0, &mut cache, |_| {
            Some(supplied.clone())
        });
        if kind == TransitionKind::Iris {
            assert!(cache.sample_error().is_none());
            assert_eq!(exposure_count(&scene), 1);
        } else {
            assert!(
                matches!(cache.sample_error(),Some(SceneSampleError::MotionBlur(error))if error.reason==MotionBlurSampleFailure::UnsupportedPictureTransition)
            );
        }
    }
    let mut moving_own = p.clone();
    let clip = clip_mut(&mut moving_own, id);
    clip.transform
        .position
        .set_at(Time::ZERO, [8.0, -4.0], true);
    clip.transform.position.set_at(ms(1000), [24.0, -4.0], true);
    for key in &mut clip.transform.position.keyframes {
        key.easing = Easing::Linear;
    }
    build_scene(&moving_own, ms(2500), 1.0, &mut cache, |_| {
        Some(supplied.clone())
    });
    assert!(
        matches!(cache.sample_error(),Some(SceneSampleError::MotionBlur(error))if error.reason==MotionBlurSampleFailure::UnsupportedPictureTransition)
    );
    for bypass in [false, true] {
        let mut exempt = p.clone();
        exempt.timeline.tracks[0].camera_exempt = !bypass;
        let result = build_scene_with_options(
            &exempt,
            ms(2500),
            1.0,
            &mut cache,
            |_| Some(supplied.clone()),
            SceneOptions {
                bypass_current_camera: bypass,
                ..Default::default()
            },
        );
        assert!(cache.sample_error().is_none());
        assert_eq!(
            exposure_count(&result),
            0,
            "exempt/overview preserves the original center transition path"
        );
    }
}
