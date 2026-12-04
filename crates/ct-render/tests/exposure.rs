//! Literal exposure oracles. No source frames, devices or private media are opened.
use std::sync::Arc;

use ct_render::{
    Affine2, Compositor, Exposure, GpuContext, ImageData, Layer, LayerContent, LayerGroup,
    LayerMatte, MatteMode, Projective2, RenderTarget, Scene, headless_device,
};

fn gpu() -> GpuContext {
    headless_device().expect("exposure pixel regressions require a real or software GPU adapter")
}

#[test]
#[ignore = "Explicit generated GPU/readback cost observation; no latency acceptance threshold"]
fn measure_generated_exposure_fixture_cost() {
    let ctx = gpu();
    let mut compositor = Compositor::new(&ctx.device, &ctx.queue);
    let size = [1920, 1080];
    let ordinary = Scene {
        size,
        background: [0.0; 4],
        layers: vec![solid([1.0, 0.0, 0.0, 0.5], 720.0, 400.0, 320.0, 180.0)],
    };
    let blurred = Scene {
        size,
        background: [0.0; 4],
        layers: vec![exposure(
            picture([1.0, 0.0, 0.0, 0.5], [320, 180]),
            std::array::from_fn(|i| at(680.0 + i as f32 * 10.0, 400.0, 320.0, 180.0)),
            size,
        )],
    };
    for (name, scene) in [("ordinary", &ordinary), ("nine-sample", &blurred)] {
        for _ in 0..3 {
            let _ = draw(&ctx, &mut compositor, scene);
        }
        let start = std::time::Instant::now();
        let mut last = Vec::new();
        for _ in 0..30 {
            last = draw(&ctx, &mut compositor, scene);
        }
        let elapsed = start.elapsed();
        px(&last, 1920, 800, 480, [128, 0, 0, 128]);
        println!(
            "GENERATED_EXPOSURE_COST {name}:30 frames1920x1080,320x180 center source,{:.3}ms total,{:.3}ms/frame; includes target allocation and synchronous readback",
            elapsed.as_secs_f64() * 1000.0,
            elapsed.as_secs_f64() * 1000.0 / 30.0
        );
    }
}

fn solid(color: [f32; 4], left: f32, top: f32, width: f32, height: f32) -> Layer {
    Layer::new(
        LayerContent::Solid(color),
        Affine2::rect(
            [left + width / 2.0, top + height / 2.0],
            [width, height],
            0.0,
        ),
    )
}

fn picture(color: [f32; 4], size: [u32; 2]) -> Scene {
    Scene {
        size,
        background: [0.0; 4],
        layers: vec![solid(color, 0.0, 0.0, size[0] as f32, size[1] as f32)],
    }
}

fn at(left: f32, top: f32, width: f32, height: f32) -> Projective2 {
    Projective2::affine(Affine2::rect(
        [left + width / 2.0, top + height / 2.0],
        [width, height],
        0.0,
    ))
}

fn exposure(source: Scene, transforms: [Projective2; 9], size: [u32; 2]) -> Layer {
    Layer::new(
        LayerContent::Exposure(Box::new(Exposure {
            source: Box::new(source),
            samples: Vec::new(),
            transforms: transforms.map(Into::into),
            size,
            max_dimension: 4096,
        })),
        Affine2::rect(
            [size[0] as f32 / 2.0, size[1] as f32 / 2.0],
            size.map(|v| v as f32),
            0.0,
        ),
    )
}

fn draw(ctx: &GpuContext, compositor: &mut Compositor, scene: &Scene) -> Vec<u8> {
    let target = RenderTarget::new(&ctx.device, scene.size);
    compositor.render(scene, &target);
    target.read_rgba(&ctx.device, &ctx.queue)
}

fn px(pixels: &[u8], width: usize, x: usize, y: usize, expected: [u8; 4]) {
    let got: [u8; 4] = pixels[(y * width + x) * 4..][..4].try_into().unwrap();
    for channel in 0..4 {
        assert!(
            (i16::from(got[channel]) - i16::from(expected[channel])).abs() <= 1,
            "exposure pixel ({x},{y}) is {got:?}, expected {expected:?}"
        );
    }
}

#[test]
fn nine_disjoint_translations_have_one_ninth_premultiplied_alpha() {
    let ctx = gpu();
    let mut compositor = Compositor::new(&ctx.device, &ctx.queue);
    let size = [80, 12];
    let scene = Scene {
        size,
        background: [0.0; 4],
        layers: vec![exposure(
            picture([1.0, 0.0, 0.0, 1.0], [6, 6]),
            std::array::from_fn(|i| at(2.0 + i as f32 * 8.0, 3.0, 6.0, 6.0)),
            size,
        )],
    };
    let pixels = draw(&ctx, &mut compositor, &scene);
    for i in 0..9 {
        px(&pixels, 80, 4 + i * 8, 5, [28, 0, 0, 28]);
    }
    px(&pixels, 80, 0, 5, [0; 4]);
    px(&pixels, 80, 9, 5, [0; 4]);
}

#[test]
fn identical_half_alpha_samples_do_not_gain_or_lose_opacity() {
    let ctx = gpu();
    let mut compositor = Compositor::new(&ctx.device, &ctx.queue);
    let size = [12, 12];
    let scene = Scene {
        size,
        background: [0.0; 4],
        layers: vec![exposure(
            picture([1.0, 0.0, 0.0, 0.5], [8, 8]),
            [at(2.0, 2.0, 8.0, 8.0); 9],
            size,
        )],
    };
    let pixels = draw(&ctx, &mut compositor, &scene);
    px(&pixels, 12, 5, 5, [128, 0, 0, 128]);
    px(&pixels, 12, 0, 5, [0; 4]);
}

#[test]
fn overlapping_half_alpha_exposures_average_before_source_over_background() {
    let ctx = gpu();
    let mut compositor = Compositor::new(&ctx.device, &ctx.queue);
    let size = [32, 8];
    let layer = exposure(
        picture([1.0, 0.0, 0.0, 0.5], [12, 8]),
        std::array::from_fn(|i| at((i / 3) as f32 * 8.0, 0.0, 12.0, 8.0)),
        size,
    );
    let mut scene = Scene {
        size,
        background: [0.0; 4],
        layers: vec![layer],
    };
    let pixels = draw(&ctx, &mut compositor, &scene);
    px(&pixels, 32, 4, 4, [43, 0, 0, 43]);
    px(&pixels, 32, 9, 4, [85, 0, 0, 85]);
    px(&pixels, 32, 17, 4, [85, 0, 0, 85]);
    scene.background = [0.0, 0.0, 1.0, 1.0];
    let pixels = draw(&ctx, &mut compositor, &scene);
    px(&pixels, 32, 4, 4, [43, 0, 212, 255]);
    px(&pixels, 32, 9, 4, [85, 0, 170, 255]);
}

#[test]
fn singular_samples_contribute_transparent_without_renormalization() {
    let ctx = gpu();
    let mut compositor = Compositor::new(&ctx.device, &ctx.queue);
    let size = [8, 8];
    let mut transforms = [Projective2([[0.0; 3]; 3]); 9];
    transforms[4] = at(0.0, 0.0, 8.0, 8.0);
    let scene = Scene {
        size,
        background: [0.0; 4],
        layers: vec![exposure(
            picture([0.0, 1.0, 0.0, 1.0], size),
            transforms,
            size,
        )],
    };
    let pixels = draw(&ctx, &mut compositor, &scene);
    px(&pixels, 8, 4, 4, [0, 28, 0, 28]);
}

#[test]
fn all_singular_samples_are_transparent_control() {
    let ctx = gpu();
    let mut compositor = Compositor::new(&ctx.device, &ctx.queue);
    let size = [8, 8];
    let scene = Scene {
        size,
        background: [0.0; 4],
        layers: vec![exposure(
            picture([1.0, 0.0, 0.0, 1.0], size),
            [Projective2([[0.0; 3]; 3]); 9],
            size,
        )],
    };
    assert!(
        draw(&ctx, &mut compositor, &scene)
            .iter()
            .all(|&value| value == 0)
    );
}

#[test]
fn nonfinite_and_overflowing_inverse_samples_are_transparent() {
    let ctx = gpu();
    let mut compositor = Compositor::new(&ctx.device, &ctx.queue);
    let size = [8, 8];
    let mut transforms = [Projective2([[f32::NAN; 3]; 3]); 9];
    transforms[1] = Projective2([[f32::INFINITY; 3]; 3]);
    transforms[2] = Projective2([
        [f32::from_bits(1), 0.0, 0.0],
        [0.0, f32::from_bits(1), 0.0],
        [0.0, 0.0, 1.0],
    ]);
    transforms[4] = at(0.0, 0.0, 8.0, 8.0);
    let scene = Scene {
        size,
        background: [0.0; 4],
        layers: vec![exposure(
            picture([0.0, 0.0, 1.0, 1.0], size),
            transforms,
            size,
        )],
    };
    let pixels = draw(&ctx, &mut compositor, &scene);
    px(&pixels, 8, 4, 4, [0, 0, 28, 28]);
}

#[test]
fn complete_nested_picture_occludes_internally_then_fades_once() {
    let ctx = gpu();
    let mut compositor = Compositor::new(&ctx.device, &ctx.queue);
    let size = [8, 8];
    let mut back = solid([1.0, 0.0, 0.0, 1.0], 0.0, 0.0, 8.0, 8.0);
    let mut front = solid([0.0, 0.0, 1.0, 1.0], 4.0, 0.0, 4.0, 8.0);
    back.group = Some(LayerGroup {
        id: 51,
        opacity: 0.5,
    });
    front.group = back.group;
    let inner = Scene {
        size,
        background: [0.0; 4],
        layers: vec![back, front],
    };
    let source = Scene {
        size,
        background: [0.0; 4],
        layers: vec![Layer::new(
            LayerContent::Composition(Box::new(inner)),
            Affine2::rect([4.0; 2], [8.0; 2], 0.0),
        )],
    };
    let scene = Scene {
        size,
        background: [0.0; 4],
        layers: vec![exposure(source, [at(0.0, 0.0, 8.0, 8.0); 9], size)],
    };
    let pixels = draw(&ctx, &mut compositor, &scene);
    px(&pixels, 8, 1, 4, [128, 0, 0, 128]);
    px(&pixels, 8, 6, 4, [0, 0, 128, 128]);
}

#[test]
fn canvas_matte_applies_after_whole_exposure() {
    let ctx = gpu();
    let mut compositor = Compositor::new(&ctx.device, &ctx.queue);
    let size = [16, 8];
    let mut layer = exposure(
        picture([1.0, 0.0, 0.0, 1.0], [4, 8]),
        std::array::from_fn(|i| at((i / 3) as f32 * 4.0, 0.0, 4.0, 8.0)),
        size,
    );
    layer.matte = Some(Box::new(LayerMatte {
        layers: vec![solid([1.0; 4], 0.0, 0.0, 6.0, 8.0)],
        mode: MatteMode::Alpha,
        backdrop: None,
    }));
    let scene = Scene {
        size,
        background: [0.0; 4],
        layers: vec![layer],
    };
    let pixels = draw(&ctx, &mut compositor, &scene);
    px(&pixels, 16, 1, 4, [85, 0, 0, 85]);
    px(&pixels, 16, 5, 4, [85, 0, 0, 85]);
    px(&pixels, 16, 9, 4, [0; 4]);
}

#[test]
fn reused_source_key_with_new_pixels_does_not_reuse_old_exposure() {
    let ctx = gpu();
    let mut compositor = Compositor::new(&ctx.device, &ctx.queue);
    let size = [8, 8];
    for color in [[255, 0, 0, 255], [0, 0, 255, 255]] {
        let image = ImageData {
            key: 12345,
            serial: ImageData::next_serial(),
            width: 8,
            height: 8,
            rgba: Arc::new(color.repeat(64)),
        };
        let source = Scene {
            size,
            background: [0.0; 4],
            layers: vec![Layer::new(
                LayerContent::PremultipliedImage(image),
                Affine2::rect([4.0; 2], [8.0; 2], 0.0),
            )],
        };
        let scene = Scene {
            size,
            background: [0.0; 4],
            layers: vec![exposure(source, [at(0.0, 0.0, 8.0, 8.0); 9], size)],
        };
        px(&draw(&ctx, &mut compositor, &scene), 8, 4, 4, color);
    }
}

#[test]
fn projective_samples_keep_transparent_corners_and_literal_inner_colors() {
    let ctx = gpu();
    let mut compositor = Compositor::new(&ctx.device, &ctx.queue);
    let source = Scene {
        size: [8, 8],
        background: [0.0; 4],
        layers: vec![
            solid([1.0, 0.0, 0.0, 1.0], 0.0, 0.0, 4.0, 8.0),
            solid([0.0, 1.0, 0.0, 1.0], 4.0, 0.0, 4.0, 8.0),
        ],
    };
    let transform = Projective2::quad([[4.0, 0.0], [12.0, 0.0], [16.0, 8.0], [0.0, 8.0]]).unwrap();
    let scene = Scene {
        size: [16, 8],
        background: [0.0; 4],
        layers: vec![exposure(source, [transform; 9], [16, 8])],
    };
    let pixels = draw(&ctx, &mut compositor, &scene);
    px(&pixels, 16, 1, 1, [0; 4]);
    px(&pixels, 16, 1, 7, [255, 0, 0, 255]);
    px(&pixels, 16, 5, 4, [255, 0, 0, 255]);
    px(&pixels, 16, 10, 4, [0, 255, 0, 255]);
}
