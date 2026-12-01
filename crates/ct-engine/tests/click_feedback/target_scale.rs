use super::*;
use ct_engine::composition::scale_scene;
use ct_model::cursor::CursorTrack;
use ct_render::{Compositor, RenderTarget};

#[test]
fn nested_target_prefilter_includes_the_fitted_child_canvas_scale() {
    let mut project = project("target-nested-scale");
    project.settings.canvas = [1920, 1080];
    let timeline = std::mem::replace(&mut project.timeline, ct_model::Timeline::with_tracks(1));
    let mut group = Group::new(timeline);
    group.canvas = Some([3840, 2160]);
    let wrapper = Clip::new(
        Time::ZERO,
        t(1.0),
        ClipSource::Group(Box::new(group)),
        Time::ZERO,
        Some(t(1.0)),
    );
    project.timeline.insert_clip(0, wrapper).unwrap();
    let size = [600, 338];
    let image = || {
        Some(ImageData {
            key: 1,
            serial: 1,
            width: 1,
            height: 1,
            rgba: Arc::new(vec![20, 40, 60, 255]),
        })
    };
    let scene = build_scene(
        &project,
        t(0.3),
        size[0] as f32 / 1920.0,
        &mut SceneCache::new(),
        |_| image(),
    );
    let scene = scale_scene(scene, size);
    let LayerContent::Composition(child) = &scene.layers[0].content else {
        panic!("nested picture expected");
    };
    let LayerContent::PremultipliedImage(target) = &child.layers[1].content else {
        panic!("target expected");
    };
    let target = target.clone();
    let footprint = child.layers[1].transform.a;
    // Flatten only the neutral wrapper, preserving the half-sized picture. This
    // must select the same filtered artwork as fitting the 4K child into Full HD.
    let ClipSource::Group(group) = project.timeline.tracks[0].clips[0].source.clone() else {
        unreachable!();
    };
    project.timeline = group.timeline;
    project.timeline.tracks[0].clips[0].transform.scale.value = 0.5;
    let flat = build_scene(
        &project,
        t(0.3),
        size[0] as f32 / 1920.0,
        &mut SceneCache::new(),
        |_| image(),
    );
    let flat = scale_scene(flat, size);
    let LayerContent::PremultipliedImage(flat_target) = &flat.layers[1].content else {
        panic!("flat target expected");
    };
    std::fs::remove_file(project.media[0].cursor.as_ref().unwrap()).unwrap();
    assert!((footprint - flat.layers[1].transform.a).abs() < 1e-4);
    assert_eq!(
        (target.key, target.width),
        (flat_target.key, flat_target.width),
        "equivalent output footprints need the same target prefilter"
    );
    assert!(target.width as f32 <= footprint);
}

#[test]
fn target_stays_visible_at_small_preview_sizes_and_subpixel_centers() {
    let mut project = project("target-minification");
    project.settings.canvas = [1920, 1080];
    project.media[0].info.video[0].width = 640;
    project.media[0].info.video[0].height = 360;
    let path = project.media[0].cursor.as_ref().unwrap();
    let mut writer = CursorWriter::new(std::fs::File::create(path).unwrap(), 640, 360).unwrap();
    writer
        .write(&CursorRecord::Move {
            t: Time::ZERO,
            x: 320.0,
            y: 180.0,
            image: 0,
            visible: true,
        })
        .unwrap();
    for (at, button) in [(0.25, MouseButton::Left), (0.65, MouseButton::Right)] {
        writer
            .write(&CursorRecord::Click {
                t: t(at),
                x: 320.0,
                y: 180.0,
                button,
                down: true,
            })
            .unwrap();
    }
    writer.flush().unwrap();
    drop(writer);
    let track = CursorTrack::load(path).unwrap();
    let clip = &mut project.timeline.tracks[0].clips[0];
    let rings = clip.cursor.clicks.as_mut().unwrap();
    rings.radius = 34.0;
    rings.duration = 0.45;
    let gpu = ct_render::headless_device().unwrap();
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let mut cache = SceneCache::new();
    let mut probes = Vec::new();
    // The first two sizes reproduce English/German and Russian editor canvases.
    // Half-pixel shifts distinguish minification coverage from a lucky pixel centre.
    for size in [[600, 338], [581, 327]] {
        for offset in [0.0, 0.5] {
            project.timeline.tracks[0].clips[0].transform.position.value = [
                offset * 1920.0 / size[0] as f32,
                offset * 1080.0 / size[1] as f32,
            ];
            for (at, button) in [(0.30, MouseButton::Left), (0.70, MouseButton::Right)] {
                let active: Vec<_> = track.active_clicks(t(at), 0.45).collect();
                assert_eq!(active.len(), 1, "one press is active before rendering");
                assert_eq!(active[0].0.button, button);
                assert!((active[0].1 - 0.05 / 0.45).abs() < 1e-6);
                let scene =
                    build_scene(&project, t(at), size[0] as f32 / 1920.0, &mut cache, |_| {
                        Some(ImageData {
                            key: 1,
                            serial: 1,
                            width: 1,
                            height: 1,
                            rgba: Arc::new(vec![20, 40, 60, 255]),
                        })
                    });
                assert_eq!(scene.layers.len(), 2, "picture and target are ready");
                assert!(matches!(
                    &scene.layers[1].content,
                    LayerContent::PremultipliedImage(image) if image.width > 1
                ));
                let scene = scale_scene(scene, size);
                let footprint = scene.layers[1].transform.a;
                assert!((8.0..11.0).contains(&footprint));
                let target = RenderTarget::new(&gpu.device, size);
                let mut bare = scene.clone();
                bare.layers.pop();
                compositor.render(&bare, &target);
                let bare = target.read_rgba(&gpu.device, &gpu.queue);
                compositor.render(&scene, &target);
                let drawn = target.read_rgba(&gpu.device, &gpu.queue);
                let mut changes = [0_i64; 3];
                let mut visible_pixels = 0;
                for (before, after) in bare.as_chunks::<4>().0.iter().zip(drawn.as_chunks::<4>().0)
                {
                    let mut signal = 0;
                    for channel in 0..3 {
                        let change = i64::from(after[channel]) - i64::from(before[channel]);
                        changes[channel] += change;
                        signal += change.abs();
                    }
                    visible_pixels += usize::from(signal > 30);
                }
                probes.push((size, offset, button, visible_pixels, changes));
            }
        }
    }
    std::fs::remove_file(project.media[0].cursor.as_ref().unwrap()).unwrap();
    for (size, offset, button, visible_pixels, changes) in &probes {
        assert!(
            *visible_pixels >= 6 && changes[0] > 300 && changes[1] > 100,
            "target disappears at {size:?}, offset {offset}, {button:?}: {probes:?}"
        );
        match button {
            MouseButton::Left => {
                assert!(changes[2] > 200, "left target retains white: {changes:?}")
            }
            MouseButton::Right => assert!(
                changes[0] > changes[1] * 2 && changes[2].abs() < changes[1] / 10,
                "right target retains orange: {changes:?}"
            ),
            MouseButton::Middle => unreachable!(),
        }
    }
}
