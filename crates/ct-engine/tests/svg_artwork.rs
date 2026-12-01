//! Generated embedded artwork uses the shared preview/export composition path.
use std::sync::Arc;

use ct_engine::{
    composition::{build_scene, scale_scene},
    export::render_frame,
    scene_cache::SceneCache,
};
use ct_model::{
    Clip, ClipSource, Group, Project, Time, Timeline,
    svg::{SvgArtwork, SvgCommand, SvgFill, SvgPaint, SvgShape},
};
use ct_render::{
    Compositor, GpuContext, ImageData, LayerContent, RenderTarget, Scene, headless_device,
};

fn rectangle(size: [f64; 2], offset: [f64; 2], color: [u8; 4]) -> SvgShape {
    SvgShape {
        path: vec![
            SvgCommand::Move([0.0, 0.0]),
            SvgCommand::Line([size[0], 0.0]),
            SvgCommand::Line(size),
            SvgCommand::Line([0.0, size[1]]),
            SvgCommand::Close,
        ],
        transform: [1.0, 0.0, 0.0, 1.0, offset[0], offset[1]],
        fill: Some(SvgFill {
            paint: SvgPaint {
                original: color,
                override_color: None,
                opacity: 1.0,
                gradient: None,
            },
            even_odd: false,
        }),
        stroke: None,
    }
}

fn project() -> Project {
    let artwork = SvgArtwork {
        clip_rects: Vec::new(),
        name: "Generated colored artwork".into(),
        viewport: [32, 24],
        opacity_groups: Vec::new(),
        gradients: Vec::new(),
        shapes: vec![
            rectangle([24.0, 16.0], [4.0, 4.0], [255, 0, 0, 255]),
            rectangle([4.0, 16.0], [20.0, 4.0], [0, 0, 255, 255]),
        ],
    };
    artwork.validate().unwrap();
    let mut picture = Clip::new(
        Time::ZERO,
        Time::from_seconds(1.0),
        ClipSource::Svg(Arc::new(artwork)),
        Time::ZERO,
        None,
    );
    picture.transform.crop.value = [0.25, 0.0, 0.0, 0.0];
    let mut child = Timeline::with_tracks(1);
    child.insert_clip(0, picture).unwrap();
    let mut project = Project::default();
    project.settings.canvas = [64, 48];
    project.settings.background = [0; 4];
    let mut group = Clip::new(
        Time::ZERO,
        Time::from_seconds(1.0),
        ClipSource::Group(Box::new(Group {
            timeline: child,
            canvas: Some([32, 24]),
        })),
        Time::ZERO,
        Some(Time::from_seconds(1.0)),
    );
    group.transform.scale.value = 2.0;
    project.timeline.insert_clip(0, group).unwrap();
    project
}

fn image(scene: &Scene) -> &ImageData {
    assert_eq!(scene.layers.len(), 1);
    let LayerContent::Composition(child) = &scene.layers[0].content else {
        panic!("expected the actual nested composition");
    };
    assert_eq!(child.layers.len(), 1);
    let LayerContent::PremultipliedImage(image) = &child.layers[0].content else {
        panic!("expected the SVG raster");
    };
    image
}

fn draw(
    project: &Project,
    scale: u32,
    cache: &mut SceneCache,
    compositor: &mut Compositor,
    gpu: &GpuContext,
) -> (Scene, Vec<u8>) {
    let at = Time::from_millis(500);
    let size = [64 * scale, 48 * scale];
    let scene = scale_scene(
        build_scene(project, at, scale as f32, cache, |_| {
            panic!("embedded SVG must not ask for a decoded media frame")
        }),
        size,
    );
    assert_eq!([image(&scene).width, image(&scene).height], size);
    let target = RenderTarget::new(&gpu.device, size);
    compositor.render(&scene, &target);
    let pixels = target.read_rgba(&gpu.device, &gpu.queue);
    assert_eq!(
        pixels,
        render_frame(project, at, size, Some(gpu)).unwrap(),
        "actual frame-export pixels at display scale {scale}"
    );
    (scene, pixels)
}

fn literal_pixels(pixels: &[u8], scale: u32, fill: [u8; 4]) {
    let width = 64 * scale;
    assert_eq!(pixels.len(), (width * 48 * scale * 4) as usize);
    // Child coordinates double in the parent. The left crop removes x < 8
    // in child space, while the translated red shape ends at x=28.
    for ([x, y], expected) in [
        ([12, 24], [0; 4]), // Removed by the crop, originally inside the red shape.
        ([24, 24], fill),
        ([44, 24], [0, 0, 255, 255]),
        ([52, 24], fill),
        ([60, 24], [0; 4]), // Original transparent right margin.
        ([32, 4], [0; 4]),  // Original transparent top margin.
    ] {
        let offset = ((y * scale * width + x * scale) * 4) as usize;
        assert_eq!(
            &pixels[offset..offset + 4],
            &expected,
            "literal pixel ({x}, {y}) at display scale {scale}"
        );
    }
}

#[test]
fn svg_crop_nested_scale_and_paint_override_reach_preview_and_frame_export() {
    let gpu = headless_device().expect("GPU or software adapter");
    let mut project = project();
    let mut cache = SceneCache::new();
    cache.set_max_texture_dimension(gpu.device.limits().max_texture_dimension_2d);
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);

    let (_, normal) = draw(&project, 1, &mut cache, &mut compositor, &gpu);
    literal_pixels(&normal, 1, [255, 0, 0, 255]);
    let (held, enlarged) = draw(&project, 2, &mut cache, &mut compositor, &gpu);
    literal_pixels(&enlarged, 2, [255, 0, 0, 255]);

    let ClipSource::Group(group) = &mut project.timeline.tracks[0].clips[0].source else {
        unreachable!();
    };
    let ClipSource::Svg(artwork) = &mut group.timeline.tracks[0].clips[0].source else {
        unreachable!();
    };
    Arc::make_mut(artwork).shapes[0]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = Some([0, 255, 0, 255]);
    let (changed, green) = draw(&project, 2, &mut cache, &mut compositor, &gpu);
    literal_pixels(&green, 2, [0, 255, 0, 255]);
    assert_eq!(image(&held).key, image(&changed).key);
    assert_ne!(
        image(&held).serial,
        image(&changed).serial,
        "paint override invalidates the raster at the same size and scoped clip ID"
    );

    // A retained old scene must still upload its own bytes after the edited image.
    let target = RenderTarget::new(&gpu.device, [128, 96]);
    compositor.render(&held, &target);
    assert_eq!(target.read_rgba(&gpu.device, &gpu.queue), enlarged);
}

#[test]
fn visible_svg_layers_reuse_gpu_slots_when_cpu_rasters_do_not_fit_together() {
    let gpu = headless_device().expect("GPU or software adapter");
    let size = [64, 32];
    let mut project = Project::default();
    project.settings.canvas = size;
    project.timeline.add_track(1);
    for (track, (x, color)) in [(-16.0, [255, 0, 0, 255]), (16.0, [0, 255, 0, 255])]
        .into_iter()
        .enumerate()
    {
        let mut clip = Clip::new(
            Time::ZERO,
            Time::from_seconds(1.0),
            ClipSource::Svg(Arc::new(SvgArtwork {
                clip_rects: Vec::new(),
                name: format!("Layer {track}"),
                viewport: [32, 32],
                opacity_groups: Vec::new(),
                gradients: Vec::new(),
                shapes: vec![rectangle([32.0, 32.0], [0.0, 0.0], color)],
            })),
            Time::ZERO,
            None,
        );
        clip.transform.position.value = [x, 0.0];
        project.timeline.insert_clip(track, clip).unwrap();
    }

    let mut cache = SceneCache::new();
    // Each 36 MiB raster fits on its own, but both cannot stay in the 64 MiB cache.
    cache.set_max_texture_dimension(3072);
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, size);
    let mut previous: Option<[(u64, u64); 2]> = None;
    for at in [0, 40, 80].map(Time::from_millis) {
        let scene = build_scene(&project, at, 96.0, &mut cache, |_| {
            panic!("embedded SVG must not request decoded media")
        });
        let layers: &[_; 2] = scene
            .layers
            .as_slice()
            .try_into()
            .expect("two visible SVGs");
        let identities = layers.each_ref().map(|layer| {
            let LayerContent::PremultipliedImage(image) = &layer.content else {
                panic!("expected an SVG raster");
            };
            assert_eq!([image.width, image.height], [3072; 2]);
            (image.key, image.serial)
        });
        assert_ne!(identities[0].0, identities[1].0);
        if let Some(previous) = previous {
            for ((key, serial), (prior_key, prior_serial)) in identities.into_iter().zip(previous) {
                assert_ne!(serial, prior_serial, "the raster was regenerated");
                assert_eq!(key, prior_key, "the visible clip keeps its texture slot");
            }
        }
        previous = Some(identities);

        compositor.render(&scene, &target);
        assert_eq!(compositor.cached_textures(), 2);
        let pixels = target.read_rgba(&gpu.device, &gpu.queue);
        for (x, expected) in [(16, [255, 0, 0, 255]), (48, [0, 255, 0, 255])] {
            let offset = (16 * 64 + x) * 4;
            assert_eq!(&pixels[offset..offset + 4], &expected);
        }
    }
}
