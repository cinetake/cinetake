//! Content-inclusive motion blur: generated scenes and literal premultiplied pixels.
//! Expected values are computed here from the generated keyframes, never from the
//! production sampler, placement or animation evaluator.
use ct_engine::composition::build_scene;
use ct_engine::export::{ExportError, render_frame};
use ct_engine::scene_cache::{MotionBlurSampleFailure, SceneCache, SceneSampleError};
use ct_model::camera::{CameraView, CompositionCamera};
use ct_model::effects::MotionBlur;
use ct_model::transition::{Direction, Transition, TransitionKind};
use ct_model::{Animatable, Clip, ClipSource, Easing, Group, Project, Time, Timeline};
use ct_render::{Compositor, GpuContext, Layer, LayerContent, RenderTarget, Scene};

const SIZE: [u32; 2] = [192, 96];
/// Sample centers of an 8x4 tile moving -80..80 px over 1000 ms, observed at
/// local 500 ms with 900 ms exposure: local 100..900 ms in 100 ms steps.
const CENTERS: [u32; 9] = [32, 48, 64, 80, 96, 112, 128, 144, 160];

fn ms(value: i64) -> Time {
    Time::from_millis(value)
}

fn blur(exposure: Time, include_content: bool) -> Option<MotionBlur> {
    Some(MotionBlur {
        exposure,
        include_camera: false,
        include_content,
    })
}

fn project() -> Project {
    let mut p = Project::default();
    p.settings.canvas = SIZE;
    p.settings.background = [0; 4];
    p.timeline = Timeline::with_tracks(1);
    p
}

/// A static group whose only child moves. Transform sampling of the group sees no
/// own motion; only content sampling observes the child's motion.
fn group_project(blur: Option<MotionBlur>) -> Project {
    let mut child = Clip::new(
        Time::ZERO,
        ms(1000),
        ClipSource::Color([255, 0, 0, 255]),
        Time::ZERO,
        None,
    );
    child.transform.scale.value = 1.0 / 24.0;
    child
        .transform
        .position
        .set_at(Time::ZERO, [-80.0, 0.0], true);
    child.transform.position.set_at(ms(1000), [80.0, 0.0], true);
    for key in &mut child.transform.position.keyframes {
        key.easing = Easing::Linear;
    }
    let mut inner = Timeline::with_tracks(1);
    inner.insert_clip(0, child).unwrap();
    let mut group = Group::new(inner);
    group.canvas = Some(SIZE);
    let mut clip = Clip::new(
        ms(2000),
        ms(1000),
        ClipSource::Group(Box::new(group)),
        Time::ZERO,
        Some(ms(1000)),
    );
    clip.effects.motion_blur = blur;
    let mut p = project();
    p.timeline.insert_clip(0, clip).unwrap();
    p.timeline.validate().unwrap();
    p
}

/// A static 48x24 red rectangle whose opacity rises linearly 0 -> 1 over its first
/// 400 ms and then stays opaque.
fn ramp_project(blur: Option<MotionBlur>) -> Project {
    let mut clip = Clip::new(
        ms(2000),
        ms(1000),
        ClipSource::Color([255, 0, 0, 255]),
        Time::ZERO,
        None,
    );
    clip.transform.scale.value = 0.25;
    clip.transform.opacity = Animatable::constant(1.0);
    clip.transform.opacity.set_at(Time::ZERO, 0.0, true);
    clip.transform.opacity.set_at(ms(400), 1.0, true);
    for key in &mut clip.transform.opacity.keyframes {
        key.easing = Easing::Linear;
    }
    clip.effects.motion_blur = blur;
    let mut p = project();
    p.timeline.insert_clip(0, clip).unwrap();
    p.timeline.validate().unwrap();
    p
}

fn gpu() -> GpuContext {
    ct_render::headless_device().expect("content exposure regressions need a GPU adapter")
}

fn scene(p: &Project, at: Time) -> (Scene, SceneCache) {
    let mut cache = SceneCache::new();
    let scene = build_scene(p, at, 1.0, &mut cache, |_| None);
    (scene, cache)
}

fn pixels(gpu: &GpuContext, scene: &Scene) -> Vec<u8> {
    let target = RenderTarget::new(&gpu.device, scene.size);
    Compositor::new(&gpu.device, &gpu.queue).render(scene, &target);
    target.read_rgba(&gpu.device, &gpu.queue)
}

fn at(bytes: &[u8], x: u32, y: u32) -> [u8; 4] {
    let offset = ((y * SIZE[0] + x) * 4) as usize;
    bytes[offset..offset + 4].try_into().unwrap()
}

fn exposures(layers: &[Layer]) -> Vec<&ct_render::Exposure> {
    layers
        .iter()
        .filter_map(|layer| match &layer.content {
            LayerContent::Exposure(exposure) => Some(&**exposure),
            _ => None,
        })
        .collect()
}

#[test]
fn group_interior_motion_is_averaged_only_with_content_sampling() {
    let gpu = gpu();
    let center = ms(2500);

    // Transform sampling: the static group keeps the ordinary sharp picture.
    let (transform, _) = scene(&group_project(blur(ms(900), false)), center);
    assert!(exposures(&transform.layers).is_empty());
    let sharp = pixels(&gpu, &transform);
    assert_eq!(
        at(&sharp, 96, 48),
        [255, 0, 0, 255],
        "center pose prerequisite"
    );
    assert_eq!(at(&sharp, 32, 48), [0; 4]);

    // Content sampling: nine disjoint tiles, each 1/9 of opaque red.
    let p = group_project(blur(ms(900), true));
    let (content, cache) = scene(&p, center);
    assert!(cache.sample_error().is_none());
    let found = exposures(&content.layers);
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].samples.len(),
        8,
        "every sample time owns its own rendered picture"
    );
    let image = pixels(&gpu, &content);
    for x in CENTERS {
        assert_eq!(at(&image, x, 48), [28, 0, 0, 28], "sample tile at x={x}");
    }
    for x in [16, 40, 56, 72, 88, 104, 120, 136, 152, 176] {
        assert_eq!(at(&image, x, 48), [0; 4], "gap stays transparent at x={x}");
    }
    assert_eq!(at(&image, 96, 40), [0; 4], "tiles keep their 4 px height");

    // Preview scene and offline frame render the same pixels.
    assert_eq!(render_frame(&p, center, SIZE, Some(&gpu)).unwrap(), image);
}

#[test]
fn animated_opacity_is_a_normalized_average_not_center_or_source_over() {
    let gpu = gpu();
    let center = ms(2500);
    let rgba = |p: &Project| at(&pixels(&gpu, &scene(p, center).0), 96, 48);
    // Off and transform sampling (no own motion) keep the center opacity 1.
    assert_eq!(rgba(&ramp_project(None)), [255, 0, 0, 255]);
    let transform = ramp_project(blur(ms(900), false));
    assert!(exposures(&scene(&transform, center).0.layers).is_empty());
    assert_eq!(rgba(&transform), [255, 0, 0, 255]);
    // Samples at local 100..900 ms have opacity 0.25, 0.5, 0.75 and six times 1:
    // mean 7.5 / 9 of 255 = 212.5. Source-over stacking of these copies would stay
    // opaque (255) and the center alone is 255.
    let content = ramp_project(blur(ms(900), true));
    let pixel = rgba(&content);
    for channel in [0, 3] {
        assert!(
            (211..=214).contains(&pixel[channel]),
            "averaged premultiplied value {pixel:?}"
        );
    }
    assert_eq!(pixel[1], 0);
    assert_eq!(pixel[2], 0);
    assert_eq!(
        render_frame(&content, center, SIZE, Some(&gpu)).unwrap(),
        pixels(&gpu, &scene(&content, center).0)
    );
}

#[test]
fn zero_exposure_and_inactive_centers_keep_the_ordinary_scene() {
    let gpu = gpu();
    let zero = group_project(blur(Time::ZERO, true));
    let (result, _) = scene(&zero, ms(2500));
    assert!(exposures(&result.layers).is_empty());
    let plain = group_project(None);
    assert_eq!(
        pixels(&gpu, &result),
        pixels(&gpu, &scene(&plain, ms(2500)).0)
    );
    for outside in [ms(1999), ms(3000)] {
        let (result, _) = scene(&group_project(blur(ms(900), true)), outside);
        assert!(result.layers.is_empty(), "no picture outside the clip span");
    }
}

#[test]
fn boundary_samples_stay_inside_the_clip_and_keep_their_weight() {
    // Center at local 50 ms: samples -350..450 ms clamp to 0 for the first four.
    // Positions: four at -80 px (x=16), then local 50, 150, 250, 350, 450 ms.
    let gpu = gpu();
    let image = pixels(
        &gpu,
        &scene(&group_project(blur(ms(900), true)), ms(2050)).0,
    );
    assert_eq!(
        at(&image, 16, 48),
        [113, 0, 0, 113],
        "four clamped samples: 4/9"
    );
    for x in [24, 40, 56, 72, 88] {
        assert_eq!(
            at(&image, x, 48),
            [28, 0, 0, 28],
            "unclamped sample at x={x}"
        );
    }
    assert_eq!(at(&image, 104, 48), [0; 4], "no sample beyond local 450 ms");
}

#[test]
fn moving_camera_with_picture_transition_refuses_instead_of_rendering_sharp() {
    let mut p = group_project(Some(MotionBlur {
        exposure: ms(900),
        include_camera: true,
        include_content: true,
    }));
    let mut view = Animatable::constant(CameraView {
        center: [0.35, 0.5],
        extent: 0.5,
    });
    view.set_at(
        Time::ZERO,
        CameraView {
            center: [0.35, 0.5],
            extent: 0.5,
        },
        true,
    );
    view.set_at(
        ms(5000),
        CameraView {
            center: [0.65, 0.5],
            extent: 0.5,
        },
        true,
    );
    for key in &mut view.keyframes {
        key.easing = Easing::Linear;
    }
    p.timeline.camera = Some(CompositionCamera { view });
    let gpu = gpu();
    // Without a transition the moving camera is part of the content exposure.
    let (moving, cache) = scene(&p, ms(2500));
    assert!(cache.sample_error().is_none());
    assert_eq!(exposures(&moving.layers).len(), 1);
    p.timeline.tracks[0].clips[0].transitions.start = Some(Transition {
        kind: TransitionKind::Cube(Direction::Left),
        duration: ms(1000),
        easing: None,
    });
    let (refused, cache) = scene(&p, ms(2500));
    assert!(matches!(
        cache.sample_error(),
        Some(SceneSampleError::MotionBlur(error))
            if error.reason == MotionBlurSampleFailure::UnsupportedPictureTransition
    ));
    assert!(exposures(&refused.layers).is_empty());
    assert!(matches!(
        render_frame(&p, ms(2500), SIZE, Some(&gpu)),
        Err(ExportError::MotionBlurSample(error))
            if error.reason == MotionBlurSampleFailure::UnsupportedPictureTransition
    ));
}
