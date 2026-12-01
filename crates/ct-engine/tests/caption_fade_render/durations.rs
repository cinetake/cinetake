//! Literal asymmetric alpha and output clocks in a nested composition.

use super::fixture::{image, ms, near, project, same_pixels};
use super::output_support::{Directory, job, video};
use ct_engine::composition::build_scene;
use ct_engine::export::{export, render_frame};
use ct_engine::scene_cache::SceneCache;
use ct_model::captions::CaptionFade;
use ct_model::{Clip, ClipSource, FrameRate, Group, Project, Speed, Time};
use ct_render::{Compositor, GpuContext, Layer, LayerContent, RenderTarget, Scene};
use std::sync::atomic::AtomicBool;

fn nested(animated: bool) -> Project {
    let mut child = project();
    let cue = &mut child.timeline.captions.cues[0];
    cue.start = Time::ZERO;
    cue.end = ms(1000);
    cue.fade = animated.then(|| CaptionFade::with_durations(ms(1000), ms(500), ms(100)).unwrap());
    let mut inner = child.clone();
    inner.timeline = Project::default().timeline;
    let mut wrapper = Clip::new(
        ms(1000),
        ms(450),
        ClipSource::Group(Box::new(Group::new(child.timeline))),
        ms(100),
        Some(ms(1000)),
    );
    wrapper.speed = Speed::from_factor(2.0);
    wrapper.transform.opacity.value = 0.5;
    inner.timeline.insert_clip(0, wrapper).unwrap();
    let mut outer = inner.clone();
    outer.timeline = Project::default().timeline;
    let mut wrapper = Clip::new(
        ms(3000),
        ms(900),
        ClipSource::Group(Box::new(Group::new(inner.timeline))),
        ms(1000),
        Some(ms(1450)),
    );
    wrapper.speed = Speed::from_factor(0.5);
    wrapper.transform.opacity.value = 0.4;
    outer.timeline.insert_clip(0, wrapper).unwrap();
    outer.timeline.validate().unwrap();
    outer
}

fn caption(scene: &Scene) -> &Layer {
    assert_eq!(scene.layers.len(), 1);
    near(scene.layers[0].opacity, 0.4);
    let LayerContent::Composition(inner) = &scene.layers[0].content else {
        panic!("outer group")
    };
    assert_eq!(inner.layers.len(), 1);
    near(inner.layers[0].opacity, 0.5);
    let LayerContent::Composition(child) = &inner.layers[0].content else {
        panic!("inner group")
    };
    assert_eq!(child.layers.len(), 1);
    &child.layers[0]
}

fn render(scene: &Scene, gpu: &GpuContext) -> Vec<u8> {
    let target = RenderTarget::new(&gpu.device, [160, 120]);
    Compositor::new(&gpu.device, &gpu.queue).render(scene, &target);
    target.read_rgba(&gpu.device, &gpu.queue)
}

/// Static text/background raster with a literal alpha, never the animated curve.
fn reference(at: Time, opacity: f32, gpu: &GpuContext) -> Vec<u8> {
    let mut scene = build_scene(&nested(false), at, 1.0, &mut SceneCache::new(), |_| None);
    let LayerContent::Composition(inner) = &mut scene.layers[0].content else {
        panic!("outer group")
    };
    let LayerContent::Composition(child) = &mut inner.layers[0].content else {
        panic!("inner group")
    };
    child.layers[0].opacity = opacity;
    render(&scene, gpu)
}

#[test]
fn asymmetric_nested_preview_uses_literal_phase_and_keeps_raster_identity() {
    let project = nested(true);
    let gpu = ct_render::headless_device().unwrap();
    let mut cache = SceneCache::new();
    let mut identity = None;
    // local = 100 + (outer - 3000) ms, not the range-relative export clock.
    for (at, opacity) in [
        (3000, 0.2),
        (3150, 0.5),
        (3400, 1.0),
        (3825, 0.75),
        (3850, 0.5),
        (3875, 0.25),
    ] {
        let scene = build_scene(&project, ms(at), 1.0, &mut cache, |_| None);
        let layer = caption(&scene);
        near(layer.opacity, opacity);
        let current = image(layer);
        let key = (current.key, current.serial, layer.transform);
        if let Some(previous) = identity {
            assert_eq!(key, previous);
        } else {
            identity = Some(key);
        }
        same_pixels(
            &render(&scene, &gpu),
            &reference(ms(at), opacity, &gpu),
            "nested preview",
        );
    }
}

#[test]
fn asymmetric_nested_nonzero_ranges_match_frame_video_and_gif_outputs() {
    let project = nested(true);
    let gpu = ct_render::headless_device().unwrap();
    let directory = Directory::new();
    for (name, start, end, fps, samples) in [
        (
            "entry",
            3150,
            3300,
            20,
            [(3150, 0.5), (3200, 0.6), (3250, 0.7)],
        ),
        (
            "exit",
            3825,
            3900,
            40,
            [(3825, 0.75), (3850, 0.5), (3875, 0.25)],
        ),
    ] {
        let mut references = Vec::new();
        for (at, opacity) in samples {
            let expected = reference(ms(at), opacity, &gpu);
            assert!(
                expected != reference(ms(at), 0.0, &gpu),
                "{name} reference has visible ink"
            );
            assert!(
                expected != reference(ms(at), 1.0, &gpu),
                "{name} reference has partial alpha"
            );
            let actual = render_frame(&project, ms(at), [160, 120], Some(&gpu)).unwrap();
            same_pixels(&actual, &expected, "frame/PNG input path");
            references.push(expected);
        }
        let mut video_job = job(directory.0.join(format!("{name}.mkv")), video(None));
        video_job.range = (ms(start), ms(end));
        video_job.frame_rate = FrameRate::new(fps, 1);
        export(
            &project,
            &video_job,
            Some(&gpu),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        let mut decoder = ct_media::VideoDecoder::open(&video_job.path, None).unwrap();
        for (index, expected) in references.iter().enumerate() {
            let frame = decoder
                .next_frame()
                .unwrap()
                .expect("encoded caption frame");
            assert_eq!([frame.width, frame.height], video_job.size);
            same_pixels(
                &frame.rgba,
                expected,
                &format!("{name} lossless frame {index}"),
            );
        }
        assert!(decoder.next_frame().unwrap().is_none());
        drop(decoder);

        let mut gif_job = job(
            directory.0.join(format!("{name}.gif")),
            ct_engine::export::ExportKind::Gif,
        );
        gif_job.range = video_job.range;
        gif_job.frame_rate = video_job.frame_rate;
        let reference_path = directory.0.join(format!("{name}-reference.gif"));
        let mut writer =
            ct_media::GifWriter::create(&reference_path, 160, 120, gif_job.frame_rate).unwrap();
        for expected in &references {
            writer.write_frame(expected).unwrap();
        }
        writer.finish().unwrap();
        export(
            &project,
            &gif_job,
            Some(&gpu),
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        let mut actual = ct_media::VideoDecoder::open(&gif_job.path, None).unwrap();
        let mut expected = ct_media::VideoDecoder::open(&reference_path, None).unwrap();
        for index in 0..3 {
            let frame = actual.next_frame().unwrap().expect("actual GIF frame");
            let reference = expected.next_frame().unwrap().expect("reference GIF frame");
            same_pixels(
                &frame.rgba,
                &reference.rgba,
                &format!("{name} GIF frame {index}"),
            );
        }
        assert!(actual.next_frame().unwrap().is_none());
        assert!(expected.next_frame().unwrap().is_none());
    }
}
