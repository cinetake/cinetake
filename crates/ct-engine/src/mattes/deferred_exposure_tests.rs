//! One center matted/blurred picture, followed by the nine camera maps.
use super::*;
use ct_model::{
    Animatable, ClipSource, Easing,
    camera::{CameraView, CompositionCamera},
    effects::MotionBlur,
    matte::Matte,
    transition::{Transition, TransitionKind},
};
use ct_render::{Compositor, EffectKind, RenderTarget};

fn deferred(project: &Project, id: ClipId, time: Time) -> HashMap<ClipId, DeferredExposure> {
    let clip = project.timeline.clip(id).unwrap();
    let camera = crate::camera::for_track(project, 0, time);
    let sampling = crate::motion_blur::sampling(project, clip, 0, time, camera, true)
        .unwrap()
        .unwrap();
    assert!(sampling.defer_picture);
    HashMap::from([(
        id,
        DeferredExposure {
            sampling,
            raster_scale: camera.scale,
            texture_limit: 2048,
        },
    )])
}

#[test]
fn deferred_camera_exposure_follows_center_matte_and_blur_matches_nine_ordinary_renders_and_keeps_empty_endpoint()
 {
    const SIZE: [u32; 2] = [128, 64];
    let mut project = Project::default();
    project.settings.canvas = SIZE;
    project.settings.background = [0; 4];
    let mask_track = project.timeline.tracks[1].id;
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Color([255, 0, 0, 255]),
        Time::ZERO,
        None,
    );
    clip.transform.scale.value = 0.375; // already baked into the supplied48x24 picture
    clip.effects.matte = Some(Matte {
        source: MatteSource::Track(mask_track),
        mode: MatteMode::Alpha,
    });
    clip.effects.motion_blur = Some(MotionBlur {
        exposure: Time::from_millis(900),
        include_camera: true,
        include_content: false,
    });
    clip.transitions.start = Some(Transition {
        kind: TransitionKind::Blur,
        duration: Time::from_millis(1000),
        easing: Some(Easing::Linear),
    });
    let id = project.timeline.insert_clip(0, clip).unwrap();
    let mask = project
        .timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Color([255, 255, 255, 128]),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project.timeline.tracks[1].hidden = true;
    // Full-canvas extent1 cannot pan. These valid half-canvas views magnify
    // by2 and retain literal sample offset DELTAS around that center mapping.
    let view = CameraView {
        center: [0.5; 2],
        extent: 0.5,
    };
    let mut views = Animatable::constant(view);
    for (index, offset) in [-16, -12, -8, -4, 0, 4, 8, 12, 16].into_iter().enumerate() {
        views.set_at(
            Time::from_millis(100 + index as i64 * 100),
            CameraView {
                center: [0.5 - offset as f32 * 0.5 / 128.0, 0.5],
                extent: 0.5,
            },
            true,
        );
    }
    for key in &mut views.keyframes {
        key.easing = Easing::Hold;
    }
    project.timeline.camera = Some(CompositionCamera { view: views });
    // These generated layers are the single center-time own-posed picture and
    // its hidden matte. No frame provider, temporal source lookup or native I/O.
    let groups = vec![
        (
            0,
            id,
            vec![Layer::new(
                LayerContent::Solid([1.0, 0.0, 0.0, 1.0]),
                Affine2::rect([64.0, 32.0], [48.0, 24.0], 0.0),
            )],
        ),
        (
            1,
            mask,
            vec![Layer::new(
                LayerContent::Solid([1.0, 1.0, 1.0, 0.5]),
                Affine2::rect([72.0, 32.0], [16.0, 64.0], 0.0),
            )],
        ),
    ];
    let time = Time::from_millis(500);
    let before = project.clone();
    let exposures = deferred(&project, id, time);
    let mut cache = MediaMatteCache::default();
    let result = assemble_with_exposure(
        &project,
        time,
        &groups,
        &mut cache,
        false,
        Some(1.0),
        &exposures,
    );
    assert!(result.errors.is_empty());
    assert_eq!(result.layers.len(), 1);
    let LayerContent::Exposure(exposure) = &result.layers[0].content else {
        panic!("whole completed picture exposure expected")
    };
    let LayerContent::Composition(center_blur) = &exposure.source.layers[0].content else {
        panic!("center Blur must be inside exposure")
    };
    assert_eq!(center_blur.layers.len(), 2);
    assert!(
        center_blur.layers[0].matte.is_some(),
        "the matte is resolved before center Blur/exposure"
    );
    assert!(
        matches!(center_blur.layers[1].content,LayerContent::Effect(effect) if matches!(effect.kind,EffectKind::Blur{..}))
    );
    assert!(
        center_blur.layers[1].replace,
        "the blur replaces rather than leaves a sharp underlay"
    );
    let gpu = ct_render::headless_device().unwrap();
    let target = RenderTarget::new(&gpu.device, SIZE);
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let mut render = |layers| {
        let mut scene = Scene {
            size: SIZE,
            background: [0.0; 4],
            layers,
        };
        // Match build_scene_with_options' final owning-camera raster pass on
        // both independently assembled pictures before the compositor sees them.
        crate::camera::prepare_rasters(&mut scene);
        compositor.render(&scene, &target);
        target.read_rgba(&gpu.device, &gpu.queue)
    };
    let actual = render(result.layers);
    let mut sum = vec![0u16; actual.len()];
    // Independent literal midpoint times, not production Sampling transforms.
    // Each ordinary render keeps the SAME center layers and transition clock;
    // only the final owning camera is replaced with that sample's saved view.
    for milliseconds in [100, 200, 300, 400, 500, 600, 700, 800, 900] {
        let mut reference = project.clone();
        reference.timeline.camera = Some(CompositionCamera {
            view: Animatable::constant(
                project
                    .timeline
                    .camera
                    .as_ref()
                    .unwrap()
                    .at(Time::from_millis(milliseconds)),
            ),
        });
        for (total, value) in sum.iter_mut().zip(render(assemble(
            &reference,
            time,
            &groups,
            &mut cache,
            false,
            Some(1.0),
        ))) {
            *total += u16::from(value);
        }
    }
    let expected: Vec<u8> = sum.iter().map(|total| ((total + 4) / 9) as u8).collect();
    assert!(
        expected
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[0] > 0 && pixel[3] > 0)
    );
    for (index, (actual, expected)) in actual.iter().zip(&expected).enumerate() {
        assert!(
            actual.abs_diff(*expected) <= 1,
            "frozen one-LSB unorm rounding bound at byte{index}: actual{actual}, ordinary nine-frame average{expected}"
        );
    }
    let legacy = assemble(&project, time, &groups, &mut cache, false, Some(1.0));
    let no_deferred = assemble_with_exposure(
        &project,
        time,
        &groups,
        &mut cache,
        false,
        Some(1.0),
        &HashMap::new(),
    );
    assert!(no_deferred.errors.is_empty());
    assert_eq!(render(no_deferred.layers), render(legacy));
    let empty = assemble_with_exposure(
        &project,
        Time::ZERO,
        &groups,
        &mut cache,
        false,
        Some(1.0),
        &deferred(&project, id, Time::ZERO),
    );
    assert!(
        empty.layers.is_empty(),
        "zero-opacity center Blur is a valid transparent endpoint"
    );
    assert!(
        empty.errors.is_empty(),
        "empty pictures never call the nonempty bounds wrapper"
    );
    // Force just the nonempty wrapping boundary to fail, without rendering an
    // invalid scene or changing the production qualifier/old fallback policy.
    let mut invalid = project.clone();
    let at = invalid.timeline.find(id).unwrap();
    let clip = &mut invalid.timeline.tracks[at.track].clips[at.index];
    clip.effects.matte = None;
    clip.transitions.start = None;
    let mut invalid_groups = groups.clone();
    invalid_groups[0].2[0].transform.tx = f32::NAN;
    let rejected = assemble_with_exposure(
        &invalid,
        time,
        &invalid_groups,
        &mut cache,
        false,
        Some(1.0),
        &exposures,
    );
    assert!(rejected.layers.is_empty());
    assert_eq!(
        rejected.errors,
        vec![(id, MotionBlurSampleFailure::InvalidTransform)]
    );
    assert_eq!(project, before);
    assert!(cache.decoders.is_empty());
}
