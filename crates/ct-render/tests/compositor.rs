//! Golden tests: render small scenes offscreen and check pixels.
//! Skipped (with a message) on machines without any GPU or software adapter.

use std::sync::Arc;

use ct_render::{
    Affine2, Compositor, Effect, EffectKind, GpuContext, ImageData, Layer, LayerContent,
    Projective2, RenderTarget, Scene, headless_device,
};

fn gpu() -> Option<GpuContext> {
    match headless_device() {
        Ok(ctx) => Some(ctx),
        Err(err) => {
            eprintln!("skipping GPU test: {err}");
            None
        }
    }
}

struct Rendered {
    rgba: Vec<u8>,
    width: u32,
}

impl Rendered {
    fn px(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ]
    }
}

fn render(ctx: &GpuContext, compositor: &mut Compositor, scene: &Scene) -> Rendered {
    let target = RenderTarget::new(&ctx.device, scene.size);
    compositor.render(scene, &target);
    Rendered {
        rgba: target.read_rgba(&ctx.device, &ctx.queue),
        width: scene.size[0],
    }
}

fn assert_px(r: &Rendered, x: u32, y: u32, expected: [u8; 4]) {
    let got = r.px(x, y);
    for c in 0..4 {
        assert!(
            (got[c] as i32 - expected[c] as i32).abs() <= 2,
            "pixel ({x},{y}) = {got:?}, expected {expected:?}"
        );
    }
}

fn solid(color: [f32; 4], center: [f32; 2], size: [f32; 2], rotation: f32, opacity: f32) -> Layer {
    let mut layer = Layer::new(
        LayerContent::Solid(color),
        Affine2::rect(center, size, rotation),
    );
    layer.opacity = opacity;
    layer
}

/// 2×2 image: red, green / blue, white.
fn quad_image(key: u64, serial: u64) -> ImageData {
    ImageData {
        key,
        serial,
        width: 2,
        height: 2,
        rgba: Arc::new(vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ]),
    }
}

#[test]
fn background_and_solid_layers() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let scene = Scene {
        size: [64, 32],
        background: [0.0, 0.0, 0.0, 1.0],
        layers: vec![solid(
            [1.0, 0.0, 0.0, 1.0],
            [16.0, 16.0],
            [16.0, 16.0],
            0.0,
            1.0,
        )],
    };
    let r = render(&ctx, &mut c, &scene);
    assert_px(&r, 16, 16, [255, 0, 0, 255]);
    assert_px(&r, 2, 2, [0, 0, 0, 255]);
    assert_px(&r, 40, 16, [0, 0, 0, 255]);
}

#[test]
fn opacity_blends_over_lower_layers() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let scene = Scene {
        size: [16, 16],
        background: [0.0, 0.0, 1.0, 1.0],
        layers: vec![solid(
            [1.0, 0.0, 0.0, 1.0],
            [8.0, 8.0],
            [16.0, 16.0],
            0.0,
            0.5,
        )],
    };
    let r = render(&ctx, &mut c, &scene);
    assert_px(&r, 8, 8, [128, 0, 128, 255]);
}

#[test]
fn image_layers_are_scaled_and_cropped() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let image = quad_image(7, 1);
    let mut layer = Layer::new(
        LayerContent::Image(image.clone()),
        Affine2::rect([50.0, 50.0], [100.0, 100.0], 0.0),
    );
    let scene = Scene {
        size: [100, 100],
        background: [0.0, 0.0, 0.0, 1.0],
        layers: vec![layer.clone()],
    };
    let r = render(&ctx, &mut c, &scene);
    assert_px(&r, 10, 10, [255, 0, 0, 255]);
    assert_px(&r, 90, 10, [0, 255, 0, 255]);
    assert_px(&r, 10, 90, [0, 0, 255, 255]);
    assert_px(&r, 90, 90, [255, 255, 255, 255]);

    // Crop to the right column: green over white. (Pixels next to the crop edge blend
    // with the neighbouring texel because of bilinear filtering; check the interior.)
    layer.uv = [0.5, 0.0, 1.0, 1.0];
    let r = render(
        &ctx,
        &mut c,
        &Scene {
            layers: vec![layer],
            ..scene
        },
    );
    assert_px(&r, 90, 10, [0, 255, 0, 255]);
    assert_px(&r, 90, 90, [255, 255, 255, 255]);
    assert!(
        r.px(5, 10)[0] > 40,
        "the cropped edge starts at the column boundary"
    );
}

#[test]
fn rotation_turns_wide_rectangles_upright() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let scene = Scene {
        size: [100, 100],
        background: [0.0, 0.0, 0.0, 1.0],
        layers: vec![solid(
            [1.0, 1.0, 1.0, 1.0],
            [50.0, 50.0],
            [80.0, 10.0],
            90.0,
            1.0,
        )],
    };
    let r = render(&ctx, &mut c, &scene);
    assert_px(&r, 50, 15, [255, 255, 255, 255]);
    assert_px(&r, 15, 50, [0, 0, 0, 255]);
}

#[test]
fn textures_are_cached_by_key_and_updated_by_serial() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let layer = |image: ImageData| {
        Layer::new(
            LayerContent::Image(image),
            Affine2::rect([1.0, 1.0], [2.0, 2.0], 0.0),
        )
    };
    let scene = |image: ImageData| Scene {
        size: [2, 2],
        background: [0.0, 0.0, 0.0, 1.0],
        layers: vec![layer(image)],
    };
    let r = render(&ctx, &mut c, &scene(quad_image(1, 1)));
    assert_px(&r, 0, 0, [255, 0, 0, 255]);
    // Same key and serial with different pixels: the cached texture is reused (no upload).
    let mut changed = quad_image(1, 1);
    changed.rgba = Arc::new([0u8, 0, 0, 255].repeat(4));
    let r = render(&ctx, &mut c, &scene(changed.clone()));
    assert_px(&r, 0, 0, [255, 0, 0, 255]);
    // New serial: uploaded.
    changed.serial = 2;
    let r = render(&ctx, &mut c, &scene(changed));
    assert_px(&r, 0, 0, [0, 0, 0, 255]);
    assert_eq!(c.cached_textures(), 1);
}

#[test]
fn many_layers_grow_the_uniform_buffer() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let layers = (0..40)
        .map(|i| {
            solid(
                [i as f32 / 40.0, 0.0, 0.0, 1.0],
                [i as f32 + 0.5, 0.5],
                [1.0, 1.0],
                0.0,
                1.0,
            )
        })
        .collect();
    let r = render(
        &ctx,
        &mut c,
        &Scene {
            size: [40, 1],
            background: [0.0; 4],
            layers,
        },
    );
    let red = r.px(39, 0)[0];
    assert!(
        (red as i32 - (39.0 / 40.0 * 255.0) as i32).abs() <= 2,
        "{red}"
    );
}

#[test]
fn premultiplied_images_and_fades() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    // 1×1 premultiplied: white at 50 % coverage.
    let image = ImageData {
        key: 3,
        serial: 1,
        width: 1,
        height: 1,
        rgba: Arc::new(vec![128, 128, 128, 128]),
    };
    let half_white = Layer::new(
        LayerContent::PremultipliedImage(image),
        Affine2::rect([5.0, 5.0], [10.0, 10.0], 0.0),
    );
    let mut faded = solid([1.0, 0.0, 0.0, 1.0], [15.0, 5.0], [10.0, 10.0], 0.0, 1.0);
    faded.fade = [0.0, 0.0, 0.0, 1.0];
    let mut pink = solid([1.0, 0.0, 0.0, 1.0], [25.0, 5.0], [10.0, 10.0], 0.0, 1.0);
    pink.fade = [1.0, 1.0, 1.0, 0.5];
    let r = render(
        &ctx,
        &mut c,
        &Scene {
            size: [30, 10],
            background: [0.0, 0.0, 0.0, 1.0],
            layers: vec![half_white, faded, pink],
        },
    );
    assert_px(&r, 5, 5, [128, 128, 128, 255]);
    assert_px(&r, 15, 5, [0, 0, 0, 255]);
    assert_px(&r, 25, 5, [255, 128, 128, 255]);
}

/// White left half (x < 24), black right half, on a 48×16 target.
fn halves() -> Vec<Layer> {
    vec![
        solid([1.0, 1.0, 1.0, 1.0], [12.0, 8.0], [24.0, 16.0], 0.0, 1.0),
        solid([0.0, 0.0, 0.0, 1.0], [36.0, 8.0], [24.0, 16.0], 0.0, 1.0),
    ]
}

fn effect(kind: EffectKind, ellipse: bool, center: [f32; 2], size: [f32; 2]) -> Layer {
    Layer::new(
        LayerContent::Effect(Effect {
            kind,
            ellipse,
            feather: 0.0,
        }),
        Affine2::rect(center, size, 0.0),
    )
}

#[test]
fn blur_softens_edges_inside_the_region_only() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let mut layers = halves();
    // Region covers the top half of the image.
    layers.push(effect(
        EffectKind::Blur { radius: 9.0 },
        false,
        [24.0, 4.0],
        [48.0, 8.0],
    ));
    let r = render(
        &ctx,
        &mut c,
        &Scene {
            size: [48, 16],
            background: [0.0, 0.0, 0.0, 1.0],
            layers,
        },
    );
    let edge = r.px(24, 2)[0] as i32;
    assert!((100..=160).contains(&edge), "blurred edge is gray: {edge}");
    assert!(
        r.px(21, 2)[0] < 250 && r.px(26, 2)[0] > 5,
        "soft on both sides"
    );
    assert_px(&r, 2, 2, [255, 255, 255, 255]);
    assert_px(&r, 23, 12, [255, 255, 255, 255]);
    assert_px(&r, 24, 12, [0, 0, 0, 255]);
}

#[test]
fn pixelate_averages_blocks() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let mut layers = halves();
    layers.push(effect(
        EffectKind::Pixelate { block: 16.0 },
        false,
        [24.0, 8.0],
        [48.0, 16.0],
    ));
    let r = render(
        &ctx,
        &mut c,
        &Scene {
            size: [48, 16],
            background: [0.0, 0.0, 0.0, 1.0],
            layers,
        },
    );
    // Block 16..32 straddles the edge at 24: half white, half black.
    for x in [17, 23, 30] {
        let v = r.px(x, 8)[0] as i32;
        assert!((120..=136).contains(&v), "x={x}: {v}");
    }
    assert_px(&r, 8, 8, [255, 255, 255, 255]);
    assert_px(&r, 40, 8, [0, 0, 0, 255]);
}

#[test]
fn highlight_multiplies_and_spotlight_darkens_outside() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let white = [1.0, 1.0, 1.0, 1.0];
    let scene = |layers: Vec<Layer>| Scene {
        size: [40, 20],
        background: white,
        layers,
    };
    let r = render(
        &ctx,
        &mut c,
        &scene(vec![effect(
            EffectKind::Highlight {
                color: [1.0, 1.0, 0.0],
                strength: 1.0,
            },
            false,
            [10.0, 10.0],
            [20.0, 20.0],
        )]),
    );
    assert_px(&r, 5, 10, [255, 255, 0, 255]);
    assert_px(&r, 30, 10, [255, 255, 255, 255]);

    let r = render(
        &ctx,
        &mut c,
        &scene(vec![effect(
            EffectKind::Spotlight { dim: 0.5 },
            true,
            [20.0, 10.0],
            [20.0, 20.0],
        )]),
    );
    assert_px(&r, 20, 10, [255, 255, 255, 255]);
    assert_px(&r, 2, 10, [128, 128, 128, 255]);
    // Corner of the bounding box lies outside the ellipse.
    assert_px(&r, 11, 1, [128, 128, 128, 255]);
}

#[test]
fn magnify_enlarges_around_the_centre() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let mut layers = halves();
    // Lens centred on the edge at x = 24 with 4× zoom: the edge stays in the middle,
    // and pixels near it show what was a quarter as far away.
    layers.push(effect(
        EffectKind::Magnify { zoom: 4.0 },
        false,
        [24.0, 8.0],
        [32.0, 16.0],
    ));
    let r = render(
        &ctx,
        &mut c,
        &Scene {
            size: [48, 16],
            background: [0.0, 0.0, 0.0, 1.0],
            layers,
        },
    );
    assert_px(&r, 12, 8, [255, 255, 255, 255]);
    assert_px(&r, 36, 8, [0, 0, 0, 255]);
    let inside = (r.px(22, 8)[0] as i32, r.px(25, 8)[0] as i32);
    assert!(inside.0 > 200 && inside.1 < 60, "{inside:?}");
    // Pixel 23 shows x = 23.875 (a blend) instead of pure white.
    let blend = r.px(23, 8)[0];
    assert!(blend < 250 && blend > 5, "magnified edge: {blend}");
}

#[test]
fn pinned_blur_writes_every_texel_its_warped_quad_reads() {
    let Some(ctx) = gpu() else { return };
    let blur = EffectKind::Blur { radius: 6.0 };
    // An earlier frame leaves green in the blur textures everywhere.
    let green = Scene {
        size: [64, 64],
        background: [0.0, 1.0, 0.0, 1.0],
        layers: vec![effect(blur, false, [32.0, 32.0], [64.0, 64.0])],
    };
    // The region's rectangle is 24..40, but its pin pulls the first corner out to
    // (8, 8): the drawn quad reaches far beyond the rectangle.
    let mut pinned = effect(blur, false, [32.0, 32.0], [16.0, 16.0]);
    pinned.perspective =
        Some(Projective2::quad([[8.0, 8.0], [40.0, 24.0], [40.0, 40.0], [24.0, 40.0]]).unwrap());
    let gray = Scene {
        size: [64, 64],
        background: [0.5, 0.5, 0.5, 1.0],
        layers: vec![pinned],
    };
    let mut reused = Compositor::new(&ctx.device, &ctx.queue);
    render(&ctx, &mut reused, &green);
    let after_other_content = render(&ctx, &mut reused, &gray);
    let fresh = render(&ctx, &mut Compositor::new(&ctx.device, &ctx.queue), &gray);
    // A uniform backdrop blurs to itself, also in the extended part of the quad.
    for (x, y) in [(12, 12), (16, 16), (20, 16), (32, 32)] {
        assert_px(&after_other_content, x, y, [128, 128, 128, 255]);
        assert_px(&fresh, x, y, [128, 128, 128, 255]);
    }
    assert_eq!(after_other_content.rgba, fresh.rgba, "no stale texels");
}

#[test]
fn nested_renderers_and_effect_copies_are_released_once_unused() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let blur = EffectKind::Blur { radius: 6.0 };
    let inner = Scene {
        size: [32, 32],
        background: [0.0; 4],
        layers: vec![
            Layer::new(
                LayerContent::Image(quad_image(9, 1)),
                Affine2::rect([16.0, 16.0], [32.0, 32.0], 0.0),
            ),
            effect(blur, false, [16.0, 16.0], [16.0, 16.0]),
        ],
    };
    let grouped = Scene {
        size: [32, 32],
        background: [0.0, 0.0, 0.0, 1.0],
        layers: vec![
            Layer::new(
                LayerContent::Composition(Box::new(inner)),
                Affine2::rect([16.0, 16.0], [32.0, 32.0], 0.0),
            ),
            effect(blur, false, [8.0, 8.0], [8.0, 8.0]),
        ],
    };
    let plain = Scene {
        size: [32, 32],
        background: [0.0, 0.0, 0.0, 1.0],
        layers: vec![solid(
            [1.0, 0.0, 0.0, 1.0],
            [16.0, 16.0],
            [8.0, 8.0],
            0.0,
            1.0,
        )],
    };
    assert!(!c.has_nested_renderer());
    let first = render(&ctx, &mut c, &grouped);
    assert!(c.has_nested_renderer());
    assert!(c.retained_texture_bytes() > 0);
    let target = RenderTarget::new(&ctx.device, plain.size);
    for _ in 0..240 {
        c.render(&plain, &target);
    }
    assert!(
        c.retained_texture_bytes() > 0,
        "recently used textures are kept"
    );
    c.render(&plain, &target);
    assert_eq!(
        c.retained_texture_bytes(),
        0,
        "the nested renderer's textures and effect copies are released"
    );
    // Its pipelines stay ready: rebuilding them would stall the next grouped frame.
    assert!(c.has_nested_renderer());
    for _ in 0..10 {
        c.render(&plain, &target);
    }
    assert_eq!(c.retained_texture_bytes(), 0);
    // The textures are created again when needed.
    let again = render(&ctx, &mut c, &grouped);
    assert_eq!(first.rgba, again.rgba);
    assert!(c.retained_texture_bytes() > 0);
}

#[test]
fn straight_images_are_filtered_without_the_color_of_transparent_texels() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    // A dark cursor texel next to a transparent texel whose hidden color is white,
    // magnified 32 times: the soft edge must not show a white fringe.
    let image = ImageData {
        key: 11,
        serial: 1,
        width: 2,
        height: 1,
        rgba: Arc::new(vec![0, 0, 0, 255, 255, 255, 255, 0]),
    };
    let scene = Scene {
        size: [64, 16],
        background: [0.0, 0.0, 0.0, 1.0],
        layers: vec![Layer::new(
            LayerContent::Image(image),
            Affine2::rect([32.0, 8.0], [64.0, 16.0], 0.0),
        )],
    };
    let r = render(&ctx, &mut c, &scene);
    for x in 0..64 {
        assert_px(&r, x, 8, [0, 0, 0, 255]);
    }
    // Straight semi-transparent color keeps its premultiplied result.
    let half = ImageData {
        key: 12,
        serial: 1,
        width: 1,
        height: 1,
        rgba: Arc::new(vec![255, 0, 0, 128]),
    };
    let r = render(
        &ctx,
        &mut c,
        &Scene {
            size: [4, 4],
            background: [0.0, 0.0, 0.0, 1.0],
            layers: vec![Layer::new(
                LayerContent::Image(half),
                Affine2::rect([2.0, 2.0], [4.0, 4.0], 0.0),
            )],
        },
    );
    assert_px(&r, 2, 2, [128, 0, 0, 255]);
}

#[test]
fn readback_after_device_loss_is_an_error_not_a_panic() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let scene = Scene {
        size: [8, 8],
        background: [0.0, 0.0, 0.0, 1.0],
        layers: vec![solid(
            [1.0, 0.0, 0.0, 1.0],
            [4.0, 4.0],
            [4.0, 4.0],
            0.0,
            1.0,
        )],
    };
    let target = RenderTarget::new(&ctx.device, [8, 8]);
    c.render(&scene, &target);
    let rgba = target.try_read_rgba(&ctx.device, &ctx.queue).unwrap();
    assert_eq!(&rgba[(4 * 8 + 4) * 4..][..4], &[255, 0, 0, 255]);
    ctx.device.destroy();
    assert!(target.try_read_rgba(&ctx.device, &ctx.queue).is_err());
    // The thumbnail and export flow: render into a new target, then read it back.
    let lost = RenderTarget::new(&ctx.device, [8, 8]);
    c.render(&scene, &lost);
    assert!(lost.try_read_rgba(&ctx.device, &ctx.queue).is_err());
}
