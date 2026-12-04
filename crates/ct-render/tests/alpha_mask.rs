//! Alpha masks of styled layers (background removal): coverage comes from a separate
//! one-channel picture sampled at the layer's own texture coordinates. Skipped (with a
//! message) on machines without any GPU or software adapter.

use std::sync::Arc;

use ct_render::{
    Affine2, AlphaMaskStyle, Compositor, GpuContext, ImageData, Layer, LayerContent, LayerStyle,
    MaskData, RenderTarget, Scene, headless_device,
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

const RED: [u8; 4] = [230, 20, 20, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

/// A uniform red picture of 8×4 pixels.
fn red_image() -> ImageData {
    ImageData {
        key: 7,
        serial: 1,
        width: 8,
        height: 4,
        rgba: Arc::new(RED.repeat(32)),
    }
}

fn mask(serial: u64, width: u32, height: u32, coverage: Vec<u8>) -> MaskData {
    MaskData {
        key: 7,
        serial,
        width,
        height,
        coverage: Arc::new(coverage),
    }
}

/// Left half transparent, right half opaque.
fn half_mask(serial: u64) -> MaskData {
    mask(serial, 2, 1, vec![0, 255])
}

fn layer(mask: Option<(MaskData, f32, f32)>, uv: [f32; 4]) -> Layer {
    let mut layer = Layer::new(
        LayerContent::Image(red_image()),
        Affine2::rect([50.0, 50.0], [100.0, 100.0], 0.0),
    );
    layer.uv = uv;
    layer.style = Some(Box::new(LayerStyle {
        alpha_mask: mask.map(|(mask, low, high)| AlphaMaskStyle { mask, low, high }),
        ..LayerStyle::default()
    }));
    layer
}

fn render(ctx: &GpuContext, compositor: &mut Compositor, layer: Layer) -> Vec<u8> {
    let scene = Scene {
        size: [100, 100],
        background: BLUE.map(|v| v as f32 / 255.0),
        layers: vec![layer],
    };
    let target = RenderTarget::new(&ctx.device, scene.size);
    compositor.render(&scene, &target);
    target.read_rgba(&ctx.device, &ctx.queue)
}

#[track_caller]
fn assert_px(rgba: &[u8], x: usize, y: usize, expected: [u8; 4], tolerance: i32) {
    let i = (y * 100 + x) * 4;
    let got = [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]];
    for c in 0..4 {
        assert!(
            (got[c] as i32 - expected[c] as i32).abs() <= tolerance,
            "pixel ({x},{y}) = {got:?}, expected {expected:?}"
        );
    }
}

fn mix(a: [u8; 4], b: [u8; 4], t: f32) -> [u8; 4] {
    std::array::from_fn(|i| (a[i] as f32 * (1.0 - t) + b[i] as f32 * t).round() as u8)
}

#[test]
fn mask_hides_the_background_part_of_the_picture() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let rgba = render(
        &ctx,
        &mut c,
        layer(Some((half_mask(1), 0.0, 1.0)), [0.0, 0.0, 1.0, 1.0]),
    );
    // Far from the mask's soft middle: the left shows what is below, the right the clip.
    assert_px(&rgba, 5, 50, BLUE, 2);
    assert_px(&rgba, 95, 50, RED, 2);
    // Bilinear sampling makes a soft transition in the middle.
    assert_px(&rgba, 50, 50, mix(BLUE, RED, 0.5), 8);
    assert_eq!(c.cached_masks(), 1);
}

#[test]
fn mask_follows_the_layers_crop() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    // Only the right half of the picture is shown: it is all kept.
    let rgba = render(
        &ctx,
        &mut c,
        layer(Some((half_mask(1), 0.0, 1.0)), [0.75, 0.0, 1.0, 1.0]),
    );
    for x in [5, 50, 95] {
        assert_px(&rgba, x, 50, RED, 2);
    }
    // Only the left quarter is shown: it is all removed.
    let rgba = render(
        &ctx,
        &mut c,
        layer(Some((half_mask(1), 0.0, 1.0)), [0.0, 0.0, 0.25, 1.0]),
    );
    for x in [5, 50, 95] {
        assert_px(&rgba, x, 50, BLUE, 2);
    }
}

#[test]
fn ramp_moves_and_hardens_the_edge() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let grey = || mask(1, 1, 1, vec![128]);
    let half = 128.0 / 255.0;
    let rgba = render(
        &ctx,
        &mut c,
        layer(Some((grey(), 0.0, 1.0)), [0.0, 0.0, 1.0, 1.0]),
    );
    assert_px(&rgba, 50, 50, mix(BLUE, RED, half), 3);
    // Shrunk: half coverage counts as background.
    let rgba = render(
        &ctx,
        &mut c,
        layer(Some((grey(), 0.6, 1.0)), [0.0, 0.0, 1.0, 1.0]),
    );
    assert_px(&rgba, 50, 50, BLUE, 2);
    // Grown: half coverage counts as foreground.
    let rgba = render(
        &ctx,
        &mut c,
        layer(Some((grey(), 0.0, 0.4)), [0.0, 0.0, 1.0, 1.0]),
    );
    assert_px(&rgba, 50, 50, RED, 2);
    // Inverted or non-finite limits still draw a defined result.
    let rgba = render(
        &ctx,
        &mut c,
        layer(
            Some((grey(), f32::NAN, f32::NEG_INFINITY)),
            [0.0, 0.0, 1.0, 1.0],
        ),
    );
    assert_px(&rgba, 50, 50, RED, 2);
}

#[test]
fn new_mask_values_replace_the_old_ones() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let rgba = render(
        &ctx,
        &mut c,
        layer(Some((half_mask(1), 0.0, 1.0)), [0.0, 0.0, 1.0, 1.0]),
    );
    assert_px(&rgba, 5, 50, BLUE, 2);
    // The next video frame's mask uses the same key and a new serial.
    let flipped = mask(2, 2, 1, vec![255, 0]);
    let rgba = render(
        &ctx,
        &mut c,
        layer(Some((flipped, 0.0, 1.0)), [0.0, 0.0, 1.0, 1.0]),
    );
    assert_px(&rgba, 5, 50, RED, 2);
    assert_px(&rgba, 95, 50, BLUE, 2);
    // A different size replaces the texture under the same key.
    let rgba = render(
        &ctx,
        &mut c,
        layer(
            Some((mask(3, 1, 1, vec![0]), 0.0, 1.0)),
            [0.0, 0.0, 1.0, 1.0],
        ),
    );
    assert_px(&rgba, 50, 50, BLUE, 2);
    assert_eq!(c.cached_masks(), 1);
}

#[test]
fn incomplete_mask_keeps_the_whole_picture() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    // Two values for a 4×4 mask: refused, drawn without the mask (full coverage).
    let broken = mask(1, 4, 4, vec![0, 0]);
    let rgba = render(
        &ctx,
        &mut c,
        layer(Some((broken, 0.0, 1.0)), [0.0, 0.0, 1.0, 1.0]),
    );
    assert_px(&rgba, 5, 50, RED, 2);
    assert_eq!(c.cached_masks(), 0);
}

#[test]
fn layers_without_a_mask_are_unchanged() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let rgba = render(&ctx, &mut c, layer(None, [0.0, 0.0, 1.0, 1.0]));
    for x in [5, 50, 95] {
        assert_px(&rgba, x, 50, RED, 2);
    }
    assert_eq!(c.cached_masks(), 0);
}
