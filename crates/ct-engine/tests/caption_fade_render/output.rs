use super::fixture::{ms, project, same_pixels};
use super::output_support::{Directory, job, video};
use ct_engine::composition::build_scene;
use ct_engine::export::{export, render_frame};
use ct_engine::scene_cache::SceneCache;
use ct_model::{FrameRate, Project, Time};
use ct_render::{Compositor, GpuContext, RenderTarget};
use std::sync::atomic::AtomicBool;

/// Build a static cue's image and assign an independently specified layer alpha.
/// This oracle never calls CaptionFade::opacity_at or the animated caption path.
fn expected(project: &Project, at: Time, opacity: f32, gpu: &GpuContext) -> Vec<u8> {
    let mut plain = project.clone();
    plain.timeline.captions.cues[0].fade = None;
    let mut scene = build_scene(&plain, at, 1.0, &mut SceneCache::new(), |_| None);
    assert_eq!(scene.layers.len(), 1);
    scene.layers[0].opacity = opacity;
    let target = RenderTarget::new(&gpu.device, project.settings.canvas);
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    compositor.render(&scene, &target);
    target.read_rgba(&gpu.device, &gpu.queue)
}

#[test]
fn late_burn_in_range_and_png_render_path_match_complete_caption_layer_fade() {
    let project = project();
    let directory = Directory::new();
    let gpu = ct_render::headless_device().unwrap();
    let mut job = job(directory.0.join("caption-fade.mkv"), video(None));
    job.range = (ms(1050), ms(1200));
    job.frame_rate = FrameRate::new(20, 1);
    assert_eq!(job.size, project.settings.canvas);
    let mut references = Vec::new();
    // These absolute times begin part-way through entry. Output must not restart
    // the fade at the beginning of the selected export range.
    for (at, opacity) in [(1050, 0.25), (1100, 0.5), (1150, 0.75)] {
        let reference = expected(&project, ms(at), opacity, &gpu);
        assert!(
            reference != expected(&project, ms(at), 0.0, &gpu),
            "reference contains visible caption ink"
        );
        assert!(
            reference != expected(&project, ms(at), 1.0, &gpu),
            "reference is genuinely partial opacity"
        );
        let frame = render_frame(&project, ms(at), job.size, Some(&gpu)).unwrap();
        same_pixels(&frame, &reference, "PNG render input");
        references.push(reference);
    }
    export(&project, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
    let info = ct_media::probe(&job.path).unwrap();
    assert_eq!(info.video.len(), 1);
    assert!(info.audio.is_empty());
    let mut decoder = ct_media::VideoDecoder::open(&job.path, None).unwrap();
    for (index, reference) in references.iter().enumerate() {
        let frame = decoder.next_frame().unwrap().expect("exported frame");
        assert_eq!([frame.width, frame.height], job.size);
        same_pixels(&frame.rgba, reference, &format!("burn-in frame {index}"));
    }
    assert!(decoder.next_frame().unwrap().is_none());
}

#[test]
fn gif_keeps_the_absolute_fade_clock_of_a_late_range() {
    let project = project();
    let directory = Directory::new();
    let gpu = ct_render::headless_device().unwrap();
    let mut job = job(
        directory.0.join("caption.gif"),
        ct_engine::export::ExportKind::Gif,
    );
    job.range = (ms(1050), ms(1200));
    job.frame_rate = FrameRate::new(20, 1);
    let reference_path = directory.0.join("reference.gif");
    let mut writer =
        ct_media::GifWriter::create(&reference_path, job.size[0], job.size[1], job.frame_rate)
            .unwrap();
    // Both sequences use the established palette codec: the independent oracle
    // is the input layer alpha, not GIF quantization itself.
    for (at, opacity) in [(1050, 0.25), (1100, 0.5), (1150, 0.75)] {
        writer
            .write_frame(&expected(&project, ms(at), opacity, &gpu))
            .unwrap();
    }
    writer.finish().unwrap();
    export(&project, &job, Some(&gpu), &AtomicBool::new(false), |_| {}).unwrap();
    let mut actual = ct_media::VideoDecoder::open(&job.path, None).unwrap();
    let mut reference = ct_media::VideoDecoder::open(&reference_path, None).unwrap();
    for index in 0..3 {
        let frame = actual.next_frame().unwrap().expect("exported GIF frame");
        let expected = reference
            .next_frame()
            .unwrap()
            .expect("reference GIF frame");
        assert_eq!([frame.width, frame.height], job.size);
        assert_eq!([expected.width, expected.height], job.size);
        same_pixels(&frame.rgba, &expected.rgba, &format!("GIF frame {index}"));
    }
    assert!(actual.next_frame().unwrap().is_none());
    assert!(reference.next_frame().unwrap().is_none());
}
