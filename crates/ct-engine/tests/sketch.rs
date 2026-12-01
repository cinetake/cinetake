//! Sketch progress is evaluated in the composition used by both preview and export.

use ct_engine::composition::build_scene;
use ct_engine::export::render_frame;
use ct_engine::scene_cache::SceneCache;
use ct_model::{Annotation, Clip, ClipSource, Project, Time};
use ct_render::{Compositor, LayerContent, RenderTarget, headless_device};

#[test]
fn sketch_preview_and_export_have_identical_pixels_at_each_progress() {
    let gpu = headless_device().expect("GPU or software adapter");
    let mut project = Project::default();
    project.settings.canvas = [320, 180];
    let mut annotation = Annotation::arrow([255, 0, 0, 255]);
    annotation.size = [180.0, 60.0];
    annotation.sketch = Some(ct_model::sketch::Sketch::default());
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(3.0),
                ClipSource::Annotation(Box::new(annotation)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    let mut cache = SceneCache::new();
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, [320, 180]);
    let mut previous_ink = 0;
    for ms in [0, 500, 1000] {
        let t = Time::from_millis(ms);
        let scene = build_scene(&project, t, 1.0, &mut cache, |_| None);
        assert!(matches!(
            scene.layers[0].content,
            LayerContent::PremultipliedImage(_)
        ));
        compositor.render(&scene, &target);
        let preview = target.read_rgba(&gpu.device, &gpu.queue);
        let exported = render_frame(&project, t, [320, 180], Some(&gpu)).unwrap();
        assert_eq!(preview, exported, "progress at {ms} ms");
        let ink = exported
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] > 20)
            .count();
        if ms > 0 {
            assert!(ink > previous_ink);
        }
        previous_ink = ink;
    }
}
