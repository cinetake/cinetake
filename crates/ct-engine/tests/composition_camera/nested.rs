use super::*;
use ct_engine::composition::{SceneOptions, build_scene_with_options};
use ct_model::{
    Annotation, Group, Speed,
    camera::{CameraView, CompositionCamera},
};

fn animated_child() -> Project {
    let mut child = project(1);
    child
        .timeline
        .insert_clip(0, box_clip(RED, [48.0, 48.0], 0.25))
        .unwrap();
    with_camera(
        &child,
        json!({"view": {
            "value": {"center": [0.5,0.5], "extent": 1.0}, "keyframes": [
                {"time": Time::ZERO, "value": {"center": [0.5,0.5], "extent": 1.0}, "easing": "Linear"},
                {"time": Time::from_seconds(2.0), "value": {"center": [0.375,0.5], "extent": 0.5}, "easing": "Linear"}
            ]
        }}),
        &[],
    )
}

#[test]
fn nested_camera_uses_group_source_clock_and_overview_bypasses_only_parent() {
    let child = animated_child();
    let mut original = project(1);
    let mut group = Clip::new(
        Time::from_seconds(1.0),
        Time::from_seconds(1.0),
        ClipSource::Group(Box::new(Group::new(child.timeline))),
        Time::from_seconds(0.5),
        Some(Time::from_seconds(3.0)),
    );
    group.speed = Speed::from_factor(2.0);
    group.transform.scale.value = 0.5;
    original.timeline.insert_clip(0, group).unwrap();
    let project = with_camera(&original, camera_json([0.5, 0.5], 0.5), &[]);
    let at = Time::from_seconds(1.75); // Child time .5 + (.75 * 2) = 2 seconds.
    let normal = build_scene(&project, at, 1.0, &mut SceneCache::new(), |_| None);
    assert_render_matches(
        &normal,
        &reference(vec![reference_box(RED, [64.0, 48.0], [64.0, 48.0])]),
        "retimed nested camera",
    );
    let overview = build_scene_with_options(
        &project,
        at,
        1.0,
        &mut SceneCache::new(),
        |_| None,
        SceneOptions {
            bypass_current_camera: true,
            ..Default::default()
        },
    );
    assert_render_matches(
        &overview,
        &reference(vec![reference_box(RED, [64.0, 48.0], [32.0, 24.0])]),
        "overview retains child camera",
    );
}

#[test]
fn hit_testing_inverts_each_candidate_camera_without_changing_placement() {
    let mut original = project(2);
    let moving = original
        .timeline
        .insert_clip(0, box_clip(RED, [48.0, 48.0], 0.25))
        .unwrap();
    let fixed = original
        .timeline
        .insert_clip(1, box_clip(GREEN, [64.0, 48.0], 0.125))
        .unwrap();
    let project = with_camera(&original, camera_json([0.375, 0.5], 0.5), &[1]);
    assert_eq!(
        ct_engine::composition::hit_test(&project, Time::ZERO, [80.0, 48.0]),
        Some(moving)
    );
    assert_eq!(
        ct_engine::composition::hit_test(&project, Time::ZERO, [64.0, 48.0]),
        Some(fixed)
    );
    assert_eq!(
        ct_engine::composition::hit_test(&project, Time::ZERO, [20.0, 48.0]),
        None
    );
    let original_clip = original.timeline.clip(moving).unwrap();
    let placed_clip = project.timeline.clip(moving).unwrap();
    assert_eq!(
        ct_engine::composition::placement(&original, original_clip, 0, Time::ZERO),
        ct_engine::composition::placement(&project, placed_clip, 0, Time::ZERO)
    );
    for point in [[0.0, 0.0], [64.0, 48.0], [128.0, 96.0]] {
        let map = ct_engine::camera::for_track(&project, 0, Time::ZERO);
        assert_eq!(map.invert(map.apply(point)), point);
    }
}

#[test]
fn raster_demand_accumulates_ancestor_and_local_cameras() {
    let mut child = project(1);
    let mut text = Annotation::text("Sharp");
    text.size = [16.0, 8.0];
    text.text.as_mut().unwrap().size = 6.0;
    text.text.as_mut().unwrap().padding = 0.0;
    child
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(3.0),
                ClipSource::Annotation(Box::new(text)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    child = with_camera(&child, camera_json([0.5, 0.5], 0.1), &[]);
    let mut root = project(1);
    let mut wrapper = Clip::new(
        Time::ZERO,
        Time::from_seconds(3.0),
        ClipSource::Group(Box::new(Group::new(child.timeline))),
        Time::ZERO,
        Some(Time::from_seconds(3.0)),
    );
    wrapper.transform.scale.value = 0.2;
    root.timeline.insert_clip(0, wrapper).unwrap();
    root = with_camera(&root, camera_json([0.5, 0.5], 0.1), &[]);
    let scene = build_scene(&root, Time::ZERO, 1.0, &mut SceneCache::new(), |_| None);
    let LayerContent::Composition(child) = &scene.layers[0].content else {
        panic!("group boundary");
    };
    let LayerContent::PremultipliedImage(text) = &child.layers[0].content else {
        panic!("text raster");
    };
    assert!(
        text.width >= 320,
        "16 logical pixels need cumulative 10 * .2 * 10 = 20x rasterization, got {}",
        text.width
    );
    assert!(child.size.into_iter().all(|side| side <= 4096));
}

#[test]
fn animated_camera_keeps_direct_layers_and_stable_gpu_texture_slots() {
    let mut project = project(2);
    let mut frame = box_clip(RED, [64.0, 48.0], 0.25);
    frame.effects.device_frame = Some(ct_model::effects::DeviceFrame::default());
    project.timeline.insert_clip(0, frame).unwrap();
    let mut text = Annotation::text("Camera");
    text.size = [16.0, 8.0];
    text.text.as_mut().unwrap().size = 5.0;
    text.text.as_mut().unwrap().padding = 0.0;
    project
        .timeline
        .insert_clip(
            1,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(3.0),
                ClipSource::Annotation(Box::new(text)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project.timeline.camera = Some(CompositionCamera::default());
    let gpu = headless_device().unwrap();
    let mut renderer = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, SIZE);
    let mut cache = SceneCache::new();
    for index in 0..48 {
        project.timeline.camera.as_mut().unwrap().view.value = CameraView {
            center: [0.5; 2],
            extent: 1.0 - index as f32 / 47.0 * 0.95,
        };
        let scene = build_scene(&project, Time::ZERO, 1.0, &mut cache, |_| None);
        assert!(
            scene
                .layers
                .iter()
                .all(|layer| !matches!(layer.content, LayerContent::Composition(_))),
            "ordinary clips do not allocate one full-canvas texture each"
        );
        renderer.render(&scene, &target);
        let _ = target.read_rgba(&gpu.device, &gpu.queue);
        assert!(
            renderer.cached_textures() <= 3,
            "camera zoom must replace GPU image slots"
        );
        assert!(
            renderer.retained_texture_bytes() < 16 * 1024 * 1024,
            "retained GPU images and scratch must stay bounded, got {}",
            renderer.retained_texture_bytes()
        );
        assert!(cache.device_frames.len() <= 8);
        assert_eq!(cache.annotations.len(), 1);
    }
}

#[test]
fn high_zoom_group_keeps_visible_text_as_sharp_as_the_equivalent_flat_scene() {
    let mut flat = project(1);
    flat.settings.canvas = [512, 256];
    let mut text = Annotation::text("iMi");
    text.size = [24.0, 12.0];
    text.text.as_mut().unwrap().size = 6.0;
    text.text.as_mut().unwrap().padding = 0.0;
    flat.timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(3.0),
                ClipSource::Annotation(Box::new(text)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let child = flat.timeline.clone();
    flat = with_camera(&flat, camera_json([0.5, 0.5], 0.05), &[]);
    let mut nested = flat.clone();
    nested.timeline.tracks[0].clips.clear();
    nested
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(3.0),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_seconds(3.0)),
            ),
        )
        .unwrap();
    let gpu = headless_device().unwrap();
    let target = RenderTarget::new(&gpu.device, flat.settings.canvas);
    let mut renderer = Compositor::new(&gpu.device, &gpu.queue);
    let mut render = |project: &Project| {
        let scene = build_scene(project, Time::ZERO, 1.0, &mut SceneCache::new(), |_| None);
        if let LayerContent::Composition(inner) = &scene.layers[0].content {
            assert!(
                u64::from(inner.size[0]) * u64::from(inner.size[1]) <= 4 * 512 * 256,
                "only the visible source plus sampling support needs an intermediate: {:?}",
                inner.size
            );
        }
        renderer.render(&scene, &target);
        assert!(renderer.retained_texture_bytes() < 16 * 1024 * 1024);
        target.read_rgba(&gpu.device, &gpu.queue)
    };
    let reference = render(&flat);
    let foreground = reference
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[0] > 40)
        .count();
    let edges = reference
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[0] > 40 && pixel[0] < 230)
        .count();
    assert!(
        foreground > 1_000,
        "the reference must contain visible glyphs, got {foreground} foreground pixels"
    );
    assert!(
        edges > 100,
        "the reference must contain detailed glyph edges, got {edges}"
    );
    for (canvas, scale) in [([512, 256], 1.0), ([8192, 4096], 16.0)] {
        let clip = &mut nested.timeline.tracks[0].clips[0];
        let ClipSource::Group(group) = &mut clip.source else {
            unreachable!()
        };
        group.canvas = Some(canvas);
        clip.transform.scale.value = scale;
        let actual = render(&nested);
        let difference: u64 = actual
            .iter()
            .zip(&reference)
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum();
        assert_eq!(
            difference, 0,
            "the visible high-zoom crop of {canvas:?} must not first shrink into a whole-canvas 4096px raster"
        );
    }
}

#[test]
fn cropped_group_shadow_matches_the_same_camera_with_full_source_storage() {
    let mut child = project(1);
    child
        .timeline
        .insert_clip(0, box_clip(RED, [32.0, 48.0], 0.125))
        .unwrap();
    let mut original = project(1);
    let mut group = Clip::new(
        Time::ZERO,
        Time::from_seconds(3.0),
        ClipSource::Group(Box::new(Group::new(child.timeline))),
        Time::ZERO,
        Some(Time::from_seconds(3.0)),
    );
    group.effects.shadow = Some(ct_model::effects::DropShadow {
        color: [255, 255, 0, 255],
        offset: [16.0, 0.0],
        blur: 2.0,
    });
    original.timeline.insert_clip(0, group).unwrap();
    let camera = with_camera(&original, camera_json([0.5, 0.5], 0.5), &[]);
    let actual = build_scene(&camera, Time::ZERO, 1.0, &mut SceneCache::new(), |_| None);
    let mut reference = ct_engine::composition::scale_scene(
        build_scene(&original, Time::ZERO, 2.0, &mut SceneCache::new(), |_| None),
        [256, 192],
    );
    reference.size = SIZE;
    for layer in &mut reference.layers {
        layer.transform.tx -= 64.0;
        layer.transform.ty -= 48.0;
    }
    let gpu = headless_device().unwrap();
    let target = RenderTarget::new(&gpu.device, SIZE);
    let mut renderer = Compositor::new(&gpu.device, &gpu.queue);
    renderer.render(&reference, &target);
    let expected = target.read_rgba(&gpu.device, &gpu.queue);
    assert!(
        expected
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[0] > 100 && pixel[1] > 100 && pixel[2] < 50)
            .count()
            > 100,
        "reference shadow must be visible"
    );
    renderer.render(&actual, &target);
    let actual = target.read_rgba(&gpu.device, &gpu.queue);
    let maximum = actual
        .iter()
        .zip(&expected)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap();
    let changed = actual.iter().zip(&expected).filter(|(a, b)| a != b).count();
    assert_eq!(
        changed, 0,
        "cropping source storage must retain an outer group's shadow; maximum channel difference={maximum}, changed channels={changed}"
    );
}

#[test]
fn fractional_camera_zoom_keeps_group_text_on_the_output_sampling_grid() {
    let mut flat = project(1);
    flat.settings.canvas = [512, 256];
    let mut text = Annotation::text("iMi");
    text.size = [24.0, 12.0];
    text.text.as_mut().unwrap().size = 6.0;
    text.text.as_mut().unwrap().padding = 0.0;
    flat.timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(3.0),
                ClipSource::Annotation(Box::new(text)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let child = flat.timeline.clone();
    flat = with_camera(&flat, camera_json([0.5, 0.5], 0.08), &[]);
    let mut nested = flat.clone();
    nested.timeline.tracks[0].clips.clear();
    nested
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(3.0),
                ClipSource::Group(Box::new(Group::new(child))),
                Time::ZERO,
                Some(Time::from_seconds(3.0)),
            ),
        )
        .unwrap();
    assert_render_matches(
        &build_scene(&nested, Time::ZERO, 1.0, &mut SceneCache::new(), |_| None),
        &build_scene(&flat, Time::ZERO, 1.0, &mut SceneCache::new(), |_| None),
        "fractional camera uses final output sampling grid",
    );
}
