//! Visual effects of clips through scene building, output scaling and the compositor,
//! as in export.

use ct_engine::composition::{build_scene, scale_scene};
use ct_engine::scene_cache::SceneCache;
use ct_model::effects::{DropShadow, RoundedCorners};
use ct_model::{Clip, ClipSource, Project, Time};
use ct_render::{Compositor, RenderTarget, headless_device};

#[test]
fn effects_are_scaled_with_the_clip_and_the_output() {
    let gpu = match headless_device() {
        Ok(gpu) => gpu,
        Err(err) => {
            eprintln!("skipping GPU test: {err}");
            return;
        }
    };
    // A red matte at half size on a white 64×32 canvas, rendered at twice that size.
    let mut p = Project::default();
    p.settings.canvas = [64, 32];
    p.settings.background = [255, 255, 255, 255];
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_seconds(1.0),
        ClipSource::Color([255, 0, 0, 255]),
        Time::ZERO,
        None,
    );
    clip.transform.scale.value = 0.5;
    clip.effects.corners = Some(RoundedCorners { radius: 8.0 });
    clip.effects.shadow = Some(DropShadow {
        color: [0, 0, 0, 255],
        offset: [8.0, 6.0],
        blur: 1.0,
    });
    p.timeline.insert_clip(0, clip).unwrap();

    let size = [128, 64];
    let scene = build_scene(&p, Time::ZERO, 2.0, &mut SceneCache::new(), |_| None);
    let mut compositor = Compositor::new(&gpu.device, &gpu.queue);
    let target = RenderTarget::new(&gpu.device, size);
    compositor.render(&scale_scene(scene, size), &target);
    let rgba = target.read_rgba(&gpu.device, &gpu.queue);
    let px = |x: usize, y: usize| {
        let i = (y * size[0] as usize + x) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2]]
    };
    // The matte covers x 32..96, y 16..48 of the output; its shadow is moved by
    // (8, 6) canvas pixels × 0.5 (clip) × 2 (output).
    assert_eq!(px(64, 32), [255, 0, 0]);
    assert_eq!(px(100, 40), [0, 0, 0], "shadow on the right");
    assert_eq!(px(88, 52), [0, 0, 0], "shadow below");
    assert_eq!(px(36, 50), [255, 255, 255], "left of the shadow");
    // Corners rounded with 8 × 0.5 × 2 = 8 output pixels.
    assert_eq!(px(33, 17), [255, 255, 255]);
    assert_eq!(px(36, 20), [255, 0, 0]);
}
