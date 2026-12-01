//! Procedural backgrounds: rendered offscreen and checked pixel by pixel.
//! Skipped (with a message) on machines without any GPU or software adapter.

use ct_render::{
    Affine2, Compositor, GpuContext, Layer, LayerContent, Procedural, ProceduralKind, RenderTarget,
    Scene, headless_device,
};

const KINDS: [ProceduralKind; 6] = [
    ProceduralKind::Gradient,
    ProceduralKind::Radial,
    ProceduralKind::Flow,
    ProceduralKind::Waves,
    ProceduralKind::Stripes,
    ProceduralKind::Bokeh,
];

const SIZE: [u32; 2] = [96, 54];

fn gpu() -> Option<GpuContext> {
    match headless_device() {
        Ok(ctx) => Some(ctx),
        Err(err) => {
            eprintln!("skipping GPU test: {err}");
            None
        }
    }
}

fn background(kind: ProceduralKind, time: f32, speed: f32) -> Procedural {
    Procedural {
        kind,
        colors: [
            [0.15, 0.2, 0.47, 1.0],
            [0.44, 0.25, 0.63, 1.0],
            [0.91, 0.43, 0.47, 1.0],
        ],
        time,
        speed,
        scale: 1.0,
        angle: 30.0,
    }
}

/// `content` over the whole target, on black.
fn render(ctx: &GpuContext, compositor: &mut Compositor, content: Procedural) -> Vec<u8> {
    render_layer(ctx, compositor, full_layer(content))
}

fn full_layer(content: Procedural) -> Layer {
    let [w, h] = SIZE.map(|v| v as f32);
    Layer::new(
        LayerContent::Procedural(content),
        Affine2::rect([w / 2.0, h / 2.0], [w, h], 0.0),
    )
}

fn render_layer(ctx: &GpuContext, compositor: &mut Compositor, layer: Layer) -> Vec<u8> {
    let scene = Scene {
        size: SIZE,
        background: [0.0, 0.0, 0.0, 1.0],
        layers: vec![layer],
    };
    let target = RenderTarget::new(&ctx.device, SIZE);
    compositor.render(&scene, &target);
    target.read_rgba(&ctx.device, &ctx.queue)
}

/// Largest per-channel difference between two images.
fn max_diff(a: &[u8], b: &[u8]) -> u8 {
    a.iter()
        .zip(b)
        .map(|(x, y)| x.abs_diff(*y))
        .max()
        .unwrap_or(0)
}

#[test]
fn every_kind_is_deterministic_and_still_without_speed() {
    let Some(ctx) = gpu() else { return };
    let mut first = Compositor::new(&ctx.device, &ctx.queue);
    let mut second = Compositor::new(&ctx.device, &ctx.queue);
    for kind in KINDS {
        let a = render(&ctx, &mut first, background(kind, 3.25, 1.0));
        let b = render(&ctx, &mut second, background(kind, 3.25, 1.0));
        assert_eq!(a, b, "{kind:?}: the same frame twice");
        let start = render(&ctx, &mut first, background(kind, 0.0, 0.0));
        let later = render(&ctx, &mut first, background(kind, 12.0, 0.0));
        assert_eq!(start, later, "{kind:?}: speed 0 is a still image");
    }
}

#[test]
fn every_kind_moves_over_time() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    for kind in KINDS {
        let start = render(&ctx, &mut c, background(kind, 0.0, 1.0));
        let later = render(&ctx, &mut c, background(kind, 4.0, 1.0));
        assert!(max_diff(&start, &later) > 10, "{kind:?} should move");
        // Faster speed covers the same way in less time.
        let fast = render(&ctx, &mut c, background(kind, 2.0, 2.0));
        assert!(max_diff(&later, &fast) <= 1, "{kind:?}: time × speed");
    }
}

#[test]
fn colors_stay_between_the_three_colors() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    for kind in KINDS {
        for time in [0.0, 7.5] {
            let content = background(kind, time, 1.0);
            let rgba = render(&ctx, &mut c, content);
            for channel in 0..3 {
                let values = content.colors.map(|c| (c[channel] * 255.0).round() as i32);
                let (lo, hi) = (*values.iter().min().unwrap(), *values.iter().max().unwrap());
                for px in rgba.as_chunks::<4>().0 {
                    let v = px[channel] as i32;
                    assert!(
                        v >= lo - 2 && v <= hi + 2,
                        "{kind:?} channel {channel}: {v} outside {lo}..={hi}"
                    );
                }
            }
            assert!(
                rgba.as_chunks::<4>().0.iter().all(|px| px[3] == 255),
                "opaque"
            );
        }
        // One color everywhere (within the dithering).
        let flat = Procedural {
            colors: [[0.5, 0.25, 0.75, 1.0]; 3],
            ..background(kind, 2.0, 1.0)
        };
        let rgba = render(&ctx, &mut c, flat);
        for px in rgba.as_chunks::<4>().0 {
            let expected = [128, 64, 191];
            for ch in 0..3 {
                assert!(
                    px[ch].abs_diff(expected[ch]) <= 1,
                    "{kind:?}: {px:?} vs {expected:?}"
                );
            }
        }
    }
}

#[test]
fn kinds_look_different() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let images: Vec<_> = KINDS
        .iter()
        .map(|&kind| render(&ctx, &mut c, background(kind, 1.0, 1.0)))
        .collect();
    for i in 0..images.len() {
        for j in 0..i {
            assert!(
                max_diff(&images[i], &images[j]) > 20,
                "{:?} and {:?} look alike",
                KINDS[i],
                KINDS[j]
            );
        }
    }
    // A gradient spreads the colors over the layer: dark blue at one end, coral at
    // the other (angle 30°: top left to bottom right).
    let gradient = &images[0];
    let px = |x: u32, y: u32| {
        let i = ((y * SIZE[0] + x) * 4) as usize;
        [gradient[i], gradient[i + 1], gradient[i + 2]]
    };
    let (start, end) = (px(1, 1), px(SIZE[0] - 2, SIZE[1] - 2));
    assert!(start[2] > start[0] && end[0] > end[2], "{start:?} {end:?}");
}

#[test]
fn opacity_fade_and_crop_apply() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let flat = Procedural {
        colors: [[1.0, 1.0, 1.0, 1.0]; 3],
        ..background(ProceduralKind::Flow, 0.0, 1.0)
    };
    let mut layer = full_layer(flat);
    layer.opacity = 0.5;
    layer.fade = [1.0, 0.0, 0.0, 1.0];
    let rgba = render_layer(&ctx, &mut c, layer);
    // Faded to red, half transparent over black.
    assert!(
        rgba[0].abs_diff(128) <= 2 && rgba[1] <= 1 && rgba[2] <= 1,
        "{:?}",
        &rgba[..4]
    );

    // A cropped layer shows its part of the pattern, not the whole pattern squeezed:
    // the right half of a gradient drawn over the right half of the target matches the
    // full gradient there.
    let full = render(&ctx, &mut c, background(ProceduralKind::Gradient, 0.0, 1.0));
    let [w, h] = SIZE.map(|v| v as f32);
    let mut half = full_layer(background(ProceduralKind::Gradient, 0.0, 1.0));
    half.transform = Affine2::rect([w * 0.75, h / 2.0], [w / 2.0, h], 0.0);
    half.uv = [0.5, 0.0, 1.0, 1.0];
    let cropped = render_layer(&ctx, &mut c, half);
    for y in [5, 27, 50] {
        for x in [60, 75, 90] {
            let i = ((y * SIZE[0] + x) * 4) as usize;
            assert!(
                max_diff(&full[i..i + 3], &cropped[i..i + 3]) <= 2,
                "({x}, {y}): {:?} vs {:?}",
                &full[i..i + 3],
                &cropped[i..i + 3]
            );
        }
    }
}

#[test]
fn patterns_do_not_depend_on_the_output_size() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    // The same layer at twice the resolution: every pixel of the small image matches
    // the large image at the same relative position.
    for kind in KINDS {
        let content = background(kind, 2.0, 1.0);
        let small = render(&ctx, &mut c, content);
        let big_size = [SIZE[0] * 2, SIZE[1] * 2];
        let [w, h] = big_size.map(|v| v as f32);
        let scene = Scene {
            size: big_size,
            background: [0.0, 0.0, 0.0, 1.0],
            layers: vec![Layer::new(
                LayerContent::Procedural(content),
                Affine2::rect([w / 2.0, h / 2.0], [w, h], 0.0),
            )],
        };
        let target = RenderTarget::new(&ctx.device, big_size);
        c.render(&scene, &target);
        let big = target.read_rgba(&ctx.device, &ctx.queue);
        let mut close = 0;
        let mut total = 0;
        for y in (2..SIZE[1] - 2).step_by(5) {
            for x in (2..SIZE[0] - 2).step_by(5) {
                let i = ((y * SIZE[0] + x) * 4) as usize;
                // The small pixel's centre lies between four large pixels.
                let j = (((2 * y + 1) * big_size[0] + 2 * x + 1) * 4) as usize;
                total += 1;
                if max_diff(&small[i..i + 3], &big[j..j + 3]) <= 12 {
                    close += 1;
                }
            }
        }
        // Edges of stripes and waves fall differently between pixels.
        assert!(
            close * 10 >= total * 9,
            "{kind:?}: {close} of {total} close"
        );
    }
}
