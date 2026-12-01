//! Scenes of several projects rendered by one compositor, as in the editor.

use ct_engine::composition::build_scene;
use ct_engine::scene_cache::SceneCache;
use ct_model::annotation::ShapeKind;
use ct_model::{Annotation, Clip, ClipSource, Project, Time};
use ct_render::{Compositor, RenderTarget, headless_device};

/// A 64×32 canvas with a box of `color` in the middle.
fn project_with_box(color: [u8; 4]) -> Project {
    let mut p = Project::default();
    p.settings.canvas = [64, 32];
    let mut a = Annotation::shape(ShapeKind::Rectangle, color);
    a.size = [32.0, 16.0];
    let clip = Clip::new(
        Time::ZERO,
        Time::from_seconds(1.0),
        ClipSource::Annotation(Box::new(a)),
        Time::ZERO,
        None,
    );
    p.timeline.insert_clip(0, clip).unwrap();
    p
}

#[test]
fn the_next_project_shows_its_own_annotations() {
    let gpu = match headless_device() {
        Ok(gpu) => gpu,
        Err(err) => {
            eprintln!("skipping GPU test: {err}");
            return;
        }
    };
    // The compositor lives for the whole session; every project gets a new scene
    // cache, and its first clip has the same id as the previous project's.
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, [64, 32]);
    let mut middle = |project: &Project| {
        let scene = build_scene(project, Time::ZERO, 1.0, &mut SceneCache::new(), |_| None);
        compositor.render(&scene, &target);
        let rgba = target.read_rgba(&gpu.device, &gpu.queue);
        let i = (16 * 64 + 32) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2]]
    };
    assert_eq!(middle(&project_with_box([255, 0, 0, 255])), [255, 0, 0]);
    assert_eq!(middle(&project_with_box([0, 0, 255, 255])), [0, 0, 255]);
}
