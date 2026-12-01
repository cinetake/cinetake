use super::*;
use ct_engine::composition::build_scene;
use ct_engine::scene_cache::SceneCache;
use ct_model::captions::CaptionFade;
use ct_render::{Compositor, RenderTarget};

#[test]
fn actual_png_writer_preserves_a_partially_faded_caption() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("caption.png");
    let mut project = Project::default();
    project.settings.canvas = [160, 120];
    project.settings.background = [16, 24, 32, 255];
    project
        .timeline
        .captions
        .add(Time::ZERO, Time::from_seconds(1.0), "Fade".into());
    let cue = &mut project.timeline.captions.cues[0];
    cue.style.text.size = 20.0;
    cue.style.margin = 8.0;
    cue.style.background = Some([64, 192, 96, 160]);
    let time = Time::from_millis(100);
    let gpu = ct_render::headless_device().unwrap();
    // Build the static caption, then independently set half opacity. This oracle
    // shares the established raster/compositor but does not evaluate a fade.
    let mut scene = build_scene(&project, time, 1.0, &mut SceneCache::new(), |_| None);
    assert_eq!(scene.layers.len(), 1);
    scene.layers[0].opacity = 0.5;
    let target = RenderTarget::new(&gpu.device, project.settings.canvas);
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    compositor.render(&scene, &target);
    let expected = target.read_rgba(&gpu.device, &gpu.queue);
    assert!(
        expected
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[..3] != [16, 24, 32])
    );
    project.timeline.captions.cues[0].fade = Some(CaptionFade::preset(Time::from_seconds(1.0)));
    FrameTask {
        project,
        project_path: None,
        time,
        size: [160, 120],
        path: path.clone(),
    }
    .write(&AtomicBool::new(false))
    .unwrap();
    let image = image::open(&path).unwrap().into_rgba8();
    assert_eq!(image.dimensions(), (160, 120));
    assert_eq!(image.as_raw().len(), expected.len());
    let different = image
        .as_raw()
        .iter()
        .zip(&expected)
        .position(|(a, b)| a != b);
    assert!(
        different.is_none(),
        "PNG fade: first different byte {different:?}"
    );
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
}
