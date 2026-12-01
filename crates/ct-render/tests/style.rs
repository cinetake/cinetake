//! Golden tests of styled layers (color, LUT, chroma key, mask, corners, border, shadow
//! and glow) and layer groups. Skipped (with a message) on machines without any GPU or
//! software adapter.

use std::sync::Arc;

use ct_render::{
    Affine2, BorderStyle, ChromaKeyStyle, ColorStyle, Compositor, Effect, EffectKind, GlowStyle,
    GpuContext, ImageData, Layer, LayerContent, LayerGroup, LayerStyle, LutData, LutStyle,
    MaskStyle, RenderTarget, Scene, ShadowStyle, SpotlightStyle, headless_device,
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

#[track_caller]
fn assert_px(r: &Rendered, x: u32, y: u32, expected: [u8; 4], tolerance: i32) {
    let got = r.px(x, y);
    for c in 0..4 {
        assert!(
            (got[c] as i32 - expected[c] as i32).abs() <= tolerance,
            "pixel ({x},{y}) = {got:?}, expected {expected:?}"
        );
    }
}

fn scene(size: [u32; 2], background: [f32; 4], layers: Vec<Layer>) -> Scene {
    Scene {
        size,
        background,
        layers,
    }
}

const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

fn styled_solid(color: [f32; 4], center: [f32; 2], size: [f32; 2], style: LayerStyle) -> Layer {
    let mut layer = Layer::new(LayerContent::Solid(color), Affine2::rect(center, size, 0.0));
    layer.style = Some(Box::new(style));
    layer
}

/// 2×2 image: red, green / blue, grey.
fn quad_image() -> ImageData {
    ImageData {
        key: 1,
        serial: 1,
        width: 2,
        height: 2,
        rgba: Arc::new(vec![
            230, 20, 20, 255, 20, 200, 40, 255, 30, 60, 220, 255, 128, 128, 128, 255,
        ]),
    }
}

#[test]
fn color_adjustment_matches_the_reference() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let color = ColorStyle {
        brightness: 0.05,
        contrast: 0.2,
        saturation: 0.4,
        temperature: 0.3,
        gamma: 1.3,
    };
    let mut layer = Layer::new(
        LayerContent::Image(quad_image()),
        Affine2::rect([50.0, 50.0], [100.0, 100.0], 0.0),
    );
    layer.style = Some(Box::new(LayerStyle {
        color: Some(color),
        ..LayerStyle::default()
    }));
    let r = render(&ctx, &mut c, &scene([100, 100], BLACK, vec![layer]));
    let image = quad_image();
    for (i, (x, y)) in [(10, 10), (90, 10), (10, 90), (90, 90)]
        .into_iter()
        .enumerate()
    {
        let source = [0, 1, 2].map(|c| image.rgba[i * 4 + c] as f32 / 255.0);
        let expected = color.apply(source).map(|v| (v * 255.0).round() as u8);
        assert_px(&r, x, y, [expected[0], expected[1], expected[2], 255], 2);
    }
}

/// A LUT of `size`³ entries computed by `f` from the entry's input color.
fn lut(key: u64, serial: u64, size: u32, f: impl Fn([f32; 3]) -> [f32; 3]) -> LutData {
    let n = size as usize;
    let mut rgba = Vec::with_capacity(n * n * n * 4);
    for b in 0..n {
        for g in 0..n {
            for r in 0..n {
                let input = [r, g, b].map(|v| v as f32 / (n - 1) as f32);
                let out = f(input).map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
                rgba.extend_from_slice(&[out[0], out[1], out[2], 255]);
            }
        }
    }
    LutData {
        key,
        serial,
        size,
        rgba: Arc::new(rgba),
        domain_min: [0.0; 3],
        domain_max: [1.0; 3],
    }
}

#[test]
fn luts_grade_colors_with_strength_and_domain() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let invert = lut(7, 1, 17, |c| c.map(|v| 1.0 - v));
    let input = [0.2, 0.6, 1.0, 1.0];
    let layer = |center: [f32; 2], strength: f32, lut: LutData| {
        styled_solid(
            input,
            center,
            [10.0, 10.0],
            LayerStyle {
                lut: Some(LutStyle { lut, strength }),
                ..LayerStyle::default()
            },
        )
    };
    let mut wide = invert.clone();
    wide.domain_max = [2.0; 3];
    let r = render(
        &ctx,
        &mut c,
        &scene(
            [30, 10],
            BLACK,
            vec![
                layer([5.0, 5.0], 1.0, invert.clone()),
                layer([15.0, 5.0], 0.5, invert.clone()),
                layer([25.0, 5.0], 1.0, wide),
            ],
        ),
    );
    assert_px(&r, 5, 5, [204, 102, 0, 255], 2);
    assert_px(&r, 15, 5, [128, 128, 128, 255], 2);
    // Inputs 0..2 are spread over the table: 0.6 is looked up at 0.3.
    assert_px(&r, 25, 5, [230, 179, 128, 255], 2);
    assert_eq!(c.cached_luts(), 1, "one texture per key");

    // New entries under the same key arrive with a new serial.
    let identity = lut(7, 2, 17, |c| c);
    let r = render(
        &ctx,
        &mut c,
        &scene([10, 10], BLACK, vec![layer([5.0, 5.0], 1.0, identity)]),
    );
    assert_px(&r, 5, 5, [51, 153, 255, 255], 2);
}

#[test]
fn chroma_key_removes_the_screen_and_its_tint() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let key = ChromaKeyStyle {
        color: [0.0, 177.0 / 255.0, 64.0 / 255.0],
        tolerance: 0.25,
        softness: 0.1,
        despill: 1.0,
    };
    let keyed = |color: [f32; 4], x: f32| {
        styled_solid(
            color,
            [x, 5.0],
            [10.0, 10.0],
            LayerStyle {
                chroma_key: Some(key),
                ..LayerStyle::default()
            },
        )
    };
    let blue = [0.0, 0.0, 1.0, 1.0];
    let r = render(
        &ctx,
        &mut c,
        &scene(
            [50, 10],
            blue,
            vec![
                // The screen, and the screen in shadow.
                keyed([0.0, 177.0 / 255.0, 64.0 / 255.0, 1.0], 5.0),
                keyed([0.0, 0.5, 0.18, 1.0], 15.0),
                // Grey, skin and a grey with a green cast stay.
                keyed([0.5, 0.5, 0.5, 1.0], 25.0),
                keyed([0.9, 0.7, 0.6, 1.0], 35.0),
                keyed([0.5, 0.6, 0.5, 1.0], 45.0),
            ],
        ),
    );
    assert_px(&r, 5, 5, [0, 0, 255, 255], 2);
    assert_px(&r, 15, 5, [0, 0, 255, 255], 2);
    assert_px(&r, 25, 5, [128, 128, 128, 255], 2);
    let skin = r.px(35, 5);
    assert!(skin[0] > 200 && skin[2] < 170, "skin kept: {skin:?}");
    let cast = r.px(45, 5);
    assert!(
        cast[1] <= cast[0] + 2 && cast[2] < 200,
        "the green cast is removed: {cast:?}"
    );
}

fn white_box(style: LayerStyle) -> Layer {
    styled_solid(WHITE, [20.0, 20.0], [40.0, 40.0], style)
}

#[test]
fn masks_keep_a_rectangle_or_ellipse() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let mask = MaskStyle {
        ellipse: false,
        rect: [0.25, 0.25, 0.75, 0.75],
        radius: 0.0,
        feather: 0.0,
        invert: false,
    };
    let mut draw = |mask: MaskStyle| {
        let layer = white_box(LayerStyle {
            mask: Some(mask),
            ..LayerStyle::default()
        });
        render(&ctx, &mut c, &scene([40, 40], BLACK, vec![layer]))
    };
    let r = draw(mask);
    assert_px(&r, 20, 20, [255; 4], 1);
    assert_px(&r, 11, 11, [255; 4], 1);
    assert_px(&r, 5, 5, [0, 0, 0, 255], 1);
    assert_px(&r, 32, 20, [0, 0, 0, 255], 1);

    let r = draw(MaskStyle {
        invert: true,
        ..mask
    });
    assert_px(&r, 20, 20, [0, 0, 0, 255], 1);
    assert_px(&r, 5, 5, [255; 4], 1);

    // The ellipse leaves the corners of its rectangle out.
    let r = draw(MaskStyle {
        ellipse: true,
        ..mask
    });
    assert_px(&r, 20, 20, [255; 4], 1);
    assert_px(&r, 11, 11, [0, 0, 0, 255], 1);
    assert_px(&r, 20, 11, [255; 4], 1);

    // A soft edge of 8 px: half way at the edge, full 4 px inside.
    let r = draw(MaskStyle {
        feather: 8.0,
        ..mask
    });
    let edge = r.px(20, 10)[0] as i32;
    assert!((100..=155).contains(&edge), "soft edge: {edge}");
    assert_px(&r, 20, 15, [255; 4], 2);
    assert_px(&r, 20, 5, [0, 0, 0, 255], 2);
}

#[test]
fn rounded_corners_and_border() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let layer = styled_solid(
        [1.0, 0.0, 0.0, 1.0],
        [20.0, 20.0],
        [40.0, 40.0],
        LayerStyle {
            corner_radius: 10.0,
            border: Some(BorderStyle {
                color: WHITE,
                width: 3.0,
            }),
            ..LayerStyle::default()
        },
    );
    let r = render(&ctx, &mut c, &scene([40, 40], BLACK, vec![layer]));
    assert_px(&r, 20, 20, [255, 0, 0, 255], 1);
    assert_px(&r, 20, 1, [255; 4], 1);
    assert_px(&r, 38, 20, [255; 4], 1);
    assert_px(&r, 20, 6, [255, 0, 0, 255], 1);
    // The corner is cut off, the border follows the curve.
    assert_px(&r, 1, 1, [0, 0, 0, 255], 1);
    assert_px(&r, 4, 4, [255; 4], 40);
    assert_px(&r, 8, 8, [255, 0, 0, 255], 1);
}

#[test]
fn the_border_follows_the_mask_and_ignores_wipes() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    // The left half is wiped away: the quad covers x 20..40 and shows the right half of
    // the texture, while the shape (the clip's own crop) is the whole picture.
    let mut layer = styled_solid(
        [1.0, 0.0, 0.0, 1.0],
        [30.0, 20.0],
        [20.0, 40.0],
        LayerStyle {
            shape: [-1.0, 0.0, 1.0, 1.0],
            mask: Some(MaskStyle {
                ellipse: false,
                rect: [-1.0, 0.25, 1.0, 1.0],
                radius: 0.0,
                feather: 0.0,
                invert: false,
            }),
            border: Some(BorderStyle {
                color: WHITE,
                width: 2.0,
            }),
            ..LayerStyle::default()
        },
    );
    layer.uv = [0.5, 0.0, 1.0, 1.0];
    let r = render(&ctx, &mut c, &scene([40, 40], BLACK, vec![layer]));
    // No border at the wipe edge (x = 20), one at the mask's top (y = 10) and the right.
    assert_px(&r, 20, 20, [255, 0, 0, 255], 1);
    assert_px(&r, 30, 10, [255; 4], 1);
    assert_px(&r, 30, 8, [0, 0, 0, 255], 1);
    assert_px(&r, 39, 20, [255; 4], 1);
}

fn shadow(offset: [f32; 2], blur: f32) -> ShadowStyle {
    ShadowStyle {
        color: [0.0, 0.0, 0.0, 1.0],
        offset,
        blur,
    }
}

#[test]
fn shadows_follow_the_rotated_shape_and_opacity() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    // A 20×20 square turned by 45° (a diamond reaching 14 px from its centre).
    let mut layer = Layer::new(
        LayerContent::Solid([1.0, 0.0, 0.0, 1.0]),
        Affine2::rect([20.0, 24.0], [20.0, 20.0], 45.0),
    );
    layer.style = Some(Box::new(LayerStyle {
        shadow: Some(shadow([24.0, 0.0], 1.5)),
        ..LayerStyle::default()
    }));
    let r = render(&ctx, &mut c, &scene([72, 48], WHITE, vec![layer.clone()]));
    assert_px(&r, 20, 24, [255, 0, 0, 255], 1);
    assert_px(&r, 44, 24, [0, 0, 0, 255], 2);
    // Inside the moved diamond's bounding box but outside the diamond.
    assert_px(&r, 54, 14, [255; 4], 2);
    assert_px(&r, 66, 24, [255; 4], 2);

    // A half transparent clip casts a lighter shadow.
    layer.opacity = 0.5;
    let r = render(&ctx, &mut c, &scene([72, 48], WHITE, vec![layer]));
    assert_px(&r, 44, 24, [128, 128, 128, 255], 3);
    assert_px(&r, 20, 24, [255, 128, 128, 255], 3);
}

#[test]
fn shadows_follow_what_the_chroma_key_leaves() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    // Left half green screen, right half red.
    let image = ImageData {
        key: 3,
        serial: 1,
        width: 2,
        height: 1,
        rgba: Arc::new(vec![0, 177, 64, 255, 220, 30, 30, 255]),
    };
    let mut layer = Layer::new(
        LayerContent::Image(image),
        Affine2::rect([20.0, 10.0], [40.0, 20.0], 0.0),
    );
    layer.style = Some(Box::new(LayerStyle {
        chroma_key: Some(ChromaKeyStyle {
            color: [0.0, 177.0 / 255.0, 64.0 / 255.0],
            tolerance: 0.25,
            softness: 0.1,
            despill: 0.0,
        }),
        shadow: Some(shadow([0.0, 20.0], 1.5)),
        ..LayerStyle::default()
    }));
    let r = render(&ctx, &mut c, &scene([40, 40], WHITE, vec![layer]));
    assert_px(&r, 5, 10, [255; 4], 2);
    assert_px(&r, 5, 30, [255; 4], 2);
    assert_px(&r, 35, 30, [0, 0, 0, 255], 2);
}

#[test]
fn glow_surrounds_the_shape() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let mut layer = styled_solid(
        WHITE,
        [32.0, 32.0],
        [20.0, 20.0],
        LayerStyle {
            corner_radius: 4.0,
            glow: Some(GlowStyle {
                color: [1.0, 0.8, 0.0, 1.0],
                radius: 12.0,
                intensity: 1.0,
            }),
            ..LayerStyle::default()
        },
    );
    let r = render(&ctx, &mut c, &scene([64, 64], BLACK, vec![layer.clone()]));
    assert_px(&r, 32, 32, [255; 4], 1);
    // Strong right at the edge, fading out, nothing far away.
    let near = r.px(43, 32);
    let far = r.px(52, 32);
    assert!(near[0] > 150 && near[2] < 10, "glow at the edge: {near:?}");
    assert!(far[0] < near[0] / 2, "fading: {far:?}");
    assert_px(&r, 60, 32, [0, 0, 0, 255], 2);
    assert_px(&r, 32, 4, [0, 0, 0, 255], 2);

    // Half way through a fade through white, the glow is half as strong.
    layer.fade = [1.0, 1.0, 1.0, 0.5];
    let r = render(&ctx, &mut c, &scene([64, 64], BLACK, vec![layer]));
    let faded = r.px(43, 32);
    assert!(
        (faded[0] as i32 - near[0] as i32 / 2).abs() <= 3,
        "{faded:?} vs {near:?}"
    );
}

fn grouped(mut layer: Layer, id: u64, opacity: f32) -> Layer {
    layer.group = Some(LayerGroup { id, opacity });
    layer
}

#[test]
fn groups_fade_as_one_picture() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let red = [1.0, 0.0, 0.0, 1.0];
    let green = [0.0, 1.0, 0.0, 1.0];
    // Red over 0..30, green over 10..40 of a black 40 × 30 target, in the top row
    // (0..10) as one group at half opacity, in the middle row as two groups.
    let solid = |color, x0: f32, y0: f32| {
        styled_solid(
            color,
            [x0 + 15.0, y0 + 5.0],
            [30.0, 10.0],
            LayerStyle {
                corner_radius: 0.5,
                ..LayerStyle::default()
            },
        )
    };
    let plain = |color, x0: f32, y0: f32| {
        Layer::new(
            LayerContent::Solid(color),
            Affine2::rect([x0 + 15.0, y0 + 5.0], [30.0, 10.0], 0.0),
        )
    };
    let layers = vec![
        grouped(solid(red, 0.0, 0.0), 1, 0.5),
        grouped(plain(green, 10.0, 0.0), 1, 0.5),
        grouped(plain(red, 0.0, 10.0), 2, 0.5),
        grouped(plain(green, 10.0, 10.0), 3, 0.5),
        // Ungrouped, over both groups.
        plain([0.0, 0.0, 1.0, 1.0], 25.0, 20.0),
    ];
    let r = render(&ctx, &mut c, &scene([40, 30], BLACK, layers.clone()));
    // One picture: the green layer hides the red one where they overlap.
    assert_px(&r, 5, 5, [128, 0, 0, 255], 2);
    assert_px(&r, 20, 5, [0, 128, 0, 255], 2);
    assert_px(&r, 35, 5, [0, 128, 0, 255], 2);
    // Two pictures: the red one shows through the green one.
    assert_px(&r, 5, 15, [128, 0, 0, 255], 2);
    assert_px(&r, 20, 15, [64, 128, 0, 255], 2);
    assert_px(&r, 35, 25, [0, 0, 255, 255], 1);
    assert_px(&r, 10, 25, [0, 0, 0, 255], 1);

    // Invisible groups are left out; a group may end the scene.
    let mut hidden = layers.clone();
    for layer in &mut hidden[..2] {
        layer.group = Some(LayerGroup {
            id: 1,
            opacity: 0.0,
        });
    }
    hidden.pop();
    let r = render(&ctx, &mut c, &scene([40, 30], BLACK, hidden));
    assert_px(&r, 20, 5, [0, 0, 0, 255], 1);
    assert_px(&r, 20, 15, [64, 128, 0, 255], 2);
}

#[test]
fn shadows_and_backdrop_effects_inside_groups() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    // A white 20 × 40 box over 10..30 with a black shadow 12 px to the right, on grey,
    // as a group at half opacity: the shadow fades with the box and does not show
    // through it.
    let mut square = styled_solid(
        WHITE,
        [20.0, 20.0],
        [20.0, 40.0],
        LayerStyle {
            shadow: Some(shadow([12.0, 0.0], 1.5)),
            ..LayerStyle::default()
        },
    );
    square.group = Some(LayerGroup {
        id: 7,
        opacity: 0.5,
    });
    let grey = [0.5, 0.5, 0.5, 1.0];
    let r = render(&ctx, &mut c, &scene([60, 40], grey, vec![square.clone()]));
    assert_px(&r, 14, 20, [191, 191, 191, 255], 2);
    assert_px(&r, 26, 20, [191, 191, 191, 255], 2);
    assert_px(&r, 38, 20, [64, 64, 64, 255], 2);
    assert_px(&r, 55, 20, [128, 128, 128, 255], 1);

    // A pixelate effect in the group reads the group's own picture: its block half
    // covered by the box averages the box with nothing, then fades with it.
    let mut pixelate = Layer::new(
        LayerContent::Effect(Effect {
            kind: EffectKind::Pixelate { block: 20.0 },
            ellipse: false,
            feather: 0.0,
        }),
        Affine2::rect([10.0, 20.0], [20.0, 20.0], 0.0),
    );
    pixelate.group = square.group;
    square.style = None;
    let r = render(&ctx, &mut c, &scene([60, 40], grey, vec![square, pixelate]));
    // Pixels 0..10 hold nothing, 10..20 the box: half of white at half opacity.
    let v = r.px(5, 20)[0] as i32;
    assert!((150..=170).contains(&v), "pixelated: {v}");
    assert_px(&r, 25, 20, [191, 191, 191, 255], 2);
}

#[test]
fn stand_ins_cast_shadow_and_glow_around_their_opening() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    // A black 40 × 20 stand-in over 10..50 × 10..30 of a white target, whose middle
    // (20..40 × 15..25) is an opening; its shadow falls 8 px down.
    let stand_in = |shadow: Option<ShadowStyle>, glow: Option<GlowStyle>| {
        styled_solid(
            BLACK,
            [30.0, 20.0],
            [40.0, 20.0],
            LayerStyle {
                shadow,
                glow,
                knockout: Some([0.25, 0.25, 0.75, 0.75]),
                underlay_only: true,
                ..LayerStyle::default()
            },
        )
    };
    let layers = vec![stand_in(Some(shadow([0.0, 8.0], 1.5)), None)];
    let r = render(&ctx, &mut c, &scene([60, 48], WHITE, layers));
    // The stand-in itself is not drawn.
    assert_px(&r, 15, 12, [255; 4], 1);
    // Its shadow is, also where the stand-in is (the layer it stands in for covers
    // that), but not in the opening.
    assert_px(&r, 15, 24, [0, 0, 0, 255], 2);
    assert_px(&r, 30, 34, [0, 0, 0, 255], 2);
    assert_px(&r, 30, 20, [255; 4], 1);
    assert_px(&r, 21, 24, [255; 4], 1);
    assert_px(&r, 18, 24, [0, 0, 0, 255], 2);

    let glow = GlowStyle {
        color: [1.0, 0.0, 0.0, 1.0],
        radius: 9.0,
        intensity: 1.0,
    };
    let r = render(
        &ctx,
        &mut c,
        &scene([60, 48], BLACK, vec![stand_in(None, Some(glow))]),
    );
    // Strong beside it and inside its body, nothing in the opening.
    assert!(r.px(9, 20)[0] > 150, "beside: {:?}", r.px(9, 20));
    assert!(r.px(15, 20)[0] > 200, "body: {:?}", r.px(15, 20));
    assert_px(&r, 30, 20, [0, 0, 0, 255], 1);
    assert_px(&r, 22, 17, [0, 0, 0, 255], 1);
}

#[test]
fn many_styled_layers_among_backdrop_effects() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    // Twelve shadowed layers use far more uniform slots than the first buffer holds,
    // and a blur between them splits the pass once more.
    let mut layers: Vec<Layer> = (0..12)
        .map(|i| {
            styled_solid(
                [1.0, 0.0, 0.0, 1.0],
                [8.0 + 16.0 * (i % 6) as f32, 8.0 + 24.0 * (i / 6) as f32],
                [8.0, 8.0],
                LayerStyle {
                    shadow: Some(shadow([0.0, 6.0], 1.5)),
                    ..LayerStyle::default()
                },
            )
        })
        .collect();
    layers.insert(
        6,
        Layer::new(
            LayerContent::Effect(Effect {
                kind: EffectKind::Blur { radius: 6.0 },
                ellipse: false,
                feather: 0.0,
            }),
            Affine2::rect([48.0, 8.0], [96.0, 16.0], 0.0),
        ),
    );
    let r = render(&ctx, &mut c, &scene([96, 48], WHITE, layers));
    // The second row: layers over their shadows.
    for x in (8..96).step_by(16) {
        assert_px(&r, x, 32, [255, 0, 0, 255], 2);
        assert_px(&r, x, 39, [0, 0, 0, 255], 3);
    }
    // The blurred first row is soft at the layer edges.
    let edge = r.px(4, 8);
    assert!(edge[1] > 20 && edge[1] < 235, "blurred: {edge:?}");
}

/// A spotlight lighting a circle of `radius` pixels around `center` (unit square) of a
/// `size` layer, darkening the rest by 0.6.
fn spotlight(center: [f32; 2], radius: f32, size: [f32; 2]) -> SpotlightStyle {
    let [rx, ry] = [radius / size[0], radius / size[1]];
    SpotlightStyle {
        rect: [
            center[0] - rx,
            center[1] - ry,
            center[0] + rx,
            center[1] + ry,
        ],
        feather: 0.0,
        dim: 0.6,
    }
}

#[test]
fn spotlights_darken_only_the_layers_own_picture() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let grey = [0.5, 0.5, 0.5, 1.0];
    let size = [160.0, 80.0];
    // A grey 160×80 layer (x 20..180, y 10..90) on white.
    let mut draw = |layer: Layer| render(&ctx, &mut c, &scene([200, 100], WHITE, vec![layer]));
    let layer = |style: LayerStyle| styled_solid(grey, [100.0, 50.0], size, style);
    let lit = Some(spotlight([0.5, 0.5], 15.0, size));
    let dimmed = [51, 51, 51, 255];

    // Rounded corners: the cut corners keep the background.
    let r = draw(layer(LayerStyle {
        corner_radius: 20.0,
        spotlight: lit,
        ..LayerStyle::default()
    }));
    assert_px(&r, 100, 50, [128, 128, 128, 255], 2);
    assert_px(&r, 40, 50, dimmed, 2);
    assert_px(&r, 21, 11, [255; 4], 1);
    assert_px(&r, 5, 5, [255; 4], 1);

    // A mask keeping the left half: the right half keeps the background.
    let r = draw(layer(LayerStyle {
        mask: Some(MaskStyle {
            ellipse: false,
            rect: [0.0, 0.0, 0.5, 1.0],
            radius: 0.0,
            feather: 0.0,
            invert: false,
        }),
        spotlight: Some(spotlight([0.25, 0.5], 15.0, size)),
        ..LayerStyle::default()
    }));
    assert_px(&r, 60, 50, [128, 128, 128, 255], 2);
    assert_px(&r, 30, 20, dimmed, 2);
    assert_px(&r, 150, 50, [255; 4], 1);

    // A chroma key removing the left half: it keeps the background too.
    let image = ImageData {
        key: 4,
        serial: 1,
        width: 2,
        height: 1,
        rgba: Arc::new(vec![0, 177, 64, 255, 128, 128, 128, 255]),
    };
    let mut keyed = Layer::new(
        LayerContent::Image(image),
        Affine2::rect([100.0, 50.0], size, 0.0),
    );
    keyed.style = Some(Box::new(LayerStyle {
        chroma_key: Some(ChromaKeyStyle {
            color: [0.0, 177.0 / 255.0, 64.0 / 255.0],
            tolerance: 0.25,
            softness: 0.1,
            despill: 0.0,
        }),
        spotlight: Some(spotlight([0.75, 0.5], 15.0, size)),
        ..LayerStyle::default()
    }));
    let r = draw(keyed);
    assert_px(&r, 40, 50, [255; 4], 2);
    assert_px(&r, 140, 50, [128, 128, 128, 255], 2);
    assert_px(&r, 170, 20, dimmed, 2);

    // Fades through black or white take the darkened picture along.
    let mut faded = layer(LayerStyle {
        spotlight: lit,
        ..LayerStyle::default()
    });
    faded.fade = [0.0, 0.0, 0.0, 0.5];
    let r = draw(faded.clone());
    assert_px(&r, 100, 50, [64, 64, 64, 255], 2);
    assert_px(&r, 40, 50, [26, 26, 26, 255], 2);
    faded.fade = [1.0, 1.0, 1.0, 1.0];
    let r = draw(faded);
    assert_px(&r, 40, 50, [255; 4], 1);

    // A turned layer: a 40×40 square turned by 45° (a diamond reaching 28 px from its
    // centre) with a spot in its middle.
    let mut turned = Layer::new(
        LayerContent::Solid(grey),
        Affine2::rect([50.0, 50.0], [40.0, 40.0], 45.0),
    );
    turned.style = Some(Box::new(LayerStyle {
        spotlight: Some(spotlight([0.5, 0.5], 5.0, [40.0, 40.0])),
        ..LayerStyle::default()
    }));
    let r = draw(turned);
    assert_px(&r, 50, 50, [128, 128, 128, 255], 2);
    assert_px(&r, 50, 35, dimmed, 2);
    assert_px(&r, 62, 58, dimmed, 2);
    // Within the diamond's bounding box but outside the diamond.
    assert_px(&r, 30, 30, [255; 4], 1);
}

#[test]
fn glow_and_shadow_fade_with_their_clip() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    // A white clip half way through a dissolve over a blue picture.
    let blue = Layer::new(
        LayerContent::Solid([0.0, 0.0, 1.0, 1.0]),
        Affine2::rect([32.0, 32.0], [64.0, 64.0], 0.0),
    );
    let glow = LayerStyle {
        glow: Some(GlowStyle {
            color: [1.0, 0.8, 0.0, 1.0],
            radius: 12.0,
            intensity: 1.0,
        }),
        ..LayerStyle::default()
    };
    let shadowed = LayerStyle {
        shadow: Some(shadow([4.0, 0.0], 6.0)),
        ..LayerStyle::default()
    };
    let mut draw = |style: Option<&LayerStyle>, opacity: f32| {
        let mut clip = Layer::new(
            LayerContent::Solid(WHITE),
            Affine2::rect([32.0, 32.0], [30.0, 30.0], 0.0),
        );
        clip.opacity = opacity;
        clip.style = style.map(|s| Box::new(s.clone()));
        render(
            &ctx,
            &mut c,
            &scene([64, 64], BLACK, vec![blue.clone(), clip]),
        )
    };
    let plain = draw(None, 0.5);
    for style in [&glow, &shadowed] {
        // Inside the clip the dissolve shows the picture below, not the halo.
        let r = draw(Some(style), 0.5);
        for (x, y) in [(32, 32), (20, 20), (44, 40)] {
            assert_px(&r, x, y, plain.px(x, y), 2);
        }
    }
    // Outside the clip the glow fades with it.
    let full = draw(Some(&glow), 1.0).px(50, 32);
    let half = draw(Some(&glow), 0.5).px(50, 32);
    for i in 0..3 {
        let expected = (full[i] as i32 + [0, 0, 255][i]) / 2;
        assert!(
            (half[i] as i32 - expected).abs() <= 3,
            "halo at half opacity: {half:?}, at full opacity: {full:?}"
        );
    }
}

#[test]
fn shadows_never_read_what_other_passes_left_behind() {
    let Some(ctx) = gpu() else { return };
    let size = [200, 100];
    // A large shadowed picture under a small shadowed clip whose shadow is moved by a
    // fraction of a pixel.
    let mut picture = styled_solid(
        [0.0, 0.0, 1.0, 1.0],
        [100.0, 50.0],
        [180.0, 80.0],
        LayerStyle {
            shadow: Some(shadow([0.0, 0.0], 3.0)),
            ..LayerStyle::default()
        },
    );
    let small = styled_solid(
        [1.0, 0.0, 0.0, 1.0],
        [100.0, 50.0],
        [20.0, 20.0],
        LayerStyle {
            shadow: Some(shadow([5.5, 0.0], 6.0)),
            ..LayerStyle::default()
        },
    );
    let mut fresh = Compositor::new(&ctx.device, &ctx.queue);
    let r = render(
        &ctx,
        &mut fresh,
        &scene(size, WHITE, vec![picture.clone(), small.clone()]),
    );
    // Just outside the small shadow's quad the picture is untouched.
    for x in [86, 87, 88, 89, 121, 122, 123, 124] {
        assert_px(&r, x, 50, [0, 0, 255, 255], 2);
    }

    // With a clip whose large shadow and glow are blurred at reduced resolution, the
    // frame is the same after other scenes filled every scratch texture.
    let large = |center: [f32; 2], size: [f32; 2]| {
        styled_solid(
            [0.0, 1.0, 0.0, 1.0],
            center,
            size,
            LayerStyle {
                shadow: Some(ShadowStyle {
                    color: [0.0, 0.0, 0.0, 0.5],
                    offset: [10.5, 7.25],
                    blur: 330.0,
                }),
                glow: Some(GlowStyle {
                    color: [1.0, 1.0, 0.0, 1.0],
                    radius: 400.0,
                    intensity: 1.0,
                }),
                ..LayerStyle::default()
            },
        )
    };
    let checked = scene(
        size,
        WHITE,
        vec![
            picture.clone(),
            small.clone(),
            large([40.0, 30.0], [40.0, 40.0]),
        ],
    );
    let clean = render(&ctx, &mut fresh, &checked);
    let mut used = Compositor::new(&ctx.device, &ctx.queue);
    picture.style = Some(Box::new(LayerStyle {
        glow: Some(GlowStyle {
            color: [1.0, 0.0, 1.0, 1.0],
            radius: 60.0,
            intensity: 2.0,
        }),
        ..LayerStyle::default()
    }));
    let mut big = small.clone();
    big.transform = Affine2::rect([100.0, 50.0], [200.0, 100.0], 0.0);
    for dirty in [
        scene(size, WHITE, vec![big, large([150.0, 50.0], [200.0, 100.0])]),
        scene(size, WHITE, vec![picture, small]),
    ] {
        render(&ctx, &mut used, &dirty);
    }
    let again = render(&ctx, &mut used, &checked);
    for y in 0..size[1] {
        for x in 0..size[0] {
            assert_eq!(
                again.px(x, y),
                clean.px(x, y),
                "pixel ({x},{y}) after other scenes vs. fresh"
            );
        }
    }
}

/// Pixels from `start` along `step` before channel `c` reaches 250, counting those
/// above 5 (the width of a soft edge).
fn soft_edge(r: &Rendered, start: (u32, u32), step: (i32, i32), c: usize) -> u32 {
    let (mut x, mut y) = (start.0 as i32, start.1 as i32);
    let mut n = 0;
    loop {
        let v = r.px(x as u32, y as u32)[c];
        if v >= 250 {
            return n;
        }
        n += u32::from(v > 5);
        x += step.0;
        y += step.1;
    }
}

#[test]
fn ellipse_borders_and_soft_edges_are_even() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    // A wide ellipse filling a 200×100 red layer.
    let mut draw = |border: Option<BorderStyle>, feather: f32| {
        let layer = styled_solid(
            [1.0, 0.0, 0.0, 1.0],
            [100.0, 50.0],
            [200.0, 100.0],
            LayerStyle {
                mask: Some(MaskStyle {
                    ellipse: true,
                    rect: [0.0, 0.0, 1.0, 1.0],
                    radius: 0.0,
                    feather,
                    invert: false,
                }),
                border,
                ..LayerStyle::default()
            },
        );
        render(&ctx, &mut c, &scene([200, 100], BLACK, vec![layer]))
    };
    // A 4 px white border (green channel) is as wide at the ends of the major axis as
    // at the ends of the minor axis.
    let r = draw(
        Some(BorderStyle {
            color: WHITE,
            width: 4.0,
        }),
        0.0,
    );
    let white = |start: (u32, u32), step: (i32, i32)| {
        (0..20)
            .take_while(|&i| {
                let x = start.0 as i32 + i * step.0;
                let y = start.1 as i32 + i * step.1;
                r.px(x as u32, y as u32)[1] >= 128
            })
            .count()
    };
    let (side, top) = (white((0, 50), (1, 0)), white((100, 0), (0, 1)));
    assert!(
        (3..=5).contains(&side) && (3..=5).contains(&top),
        "border: {side} px at the side, {top} px at the top"
    );
    assert_px(&r, 100, 50, [255, 0, 0, 255], 1);

    // So is a 20 px soft edge (10 px inside the outline).
    let r = draw(None, 20.0);
    let side = soft_edge(&r, (0, 50), (1, 0), 0);
    let top = soft_edge(&r, (100, 0), (0, 1), 0);
    assert!(
        (side as i32 - top as i32).abs() <= 1 && (9..=11).contains(&top),
        "soft edge: {side} px at the side, {top} px at the top"
    );
}

#[test]
fn elliptic_effect_regions_have_even_soft_edges() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    // A wide elliptic spotlight with a 20 px soft edge over a white 200×100 target.
    let spot = Layer::new(
        LayerContent::Effect(Effect {
            kind: EffectKind::Spotlight { dim: 1.0 },
            ellipse: true,
            feather: 20.0,
        }),
        Affine2::rect([100.0, 50.0], [200.0, 100.0], 0.0),
    );
    let r = render(&ctx, &mut c, &scene([200, 100], WHITE, vec![spot]));
    let side = soft_edge(&r, (0, 50), (1, 0), 0);
    let top = soft_edge(&r, (100, 0), (0, 1), 0);
    assert!(
        (side as i32 - top as i32).abs() <= 1 && (18..=21).contains(&top),
        "soft edge: {side} px at the side, {top} px at the top"
    );
}

/// A red square with a large black shadow in the middle of a white canvas of 300×300
/// canvas pixels, rendered `k` times as large.
fn large_shadow(k: f32) -> Scene {
    let mut style = LayerStyle {
        shadow: Some(shadow([0.0, 0.0], 150.0)),
        ..LayerStyle::default()
    };
    style.scale(k, k);
    let size = (300.0 * k) as u32;
    scene(
        [size, size],
        WHITE,
        vec![styled_solid(
            [1.0, 0.0, 0.0, 1.0],
            [150.0 * k, 150.0 * k],
            [100.0 * k, 100.0 * k],
            style,
        )],
    )
}

#[test]
fn large_shadows_look_the_same_at_every_output_size() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    let small = render(&ctx, &mut c, &large_shadow(1.0));
    let large = render(&ctx, &mut c, &large_shadow(2.0));
    let huge = render(&ctx, &mut c, &large_shadow(4.0));
    // At equal canvas distances right of the square's edge.
    for d in [1, 10, 25, 50, 75, 99] {
        let x = 200 + d;
        let a = small.px(x, 150)[1] as i32;
        let b = large.px(2 * x, 300)[1] as i32;
        let h = huge.px(4 * x, 600)[1] as i32;
        assert!(
            (a - b).abs() <= 3 && (a - h).abs() <= 3,
            "{d} px from the edge: {a} at 1×, {b} at 2×, {h} at 4×"
        );
    }
}

#[test]
fn large_region_blurs_look_the_same_at_every_output_size() {
    let Some(ctx) = gpu() else { return };
    let mut c = Compositor::new(&ctx.device, &ctx.queue);
    // White left half, black right half, blurred by a radius of 150 canvas pixels.
    let mut draw = |k: f32| {
        let half = |x: f32, color: [f32; 4]| {
            Layer::new(
                LayerContent::Solid(color),
                Affine2::rect([x * k, 20.0 * k], [200.0 * k, 40.0 * k], 0.0),
            )
        };
        let blur = Layer::new(
            LayerContent::Effect(Effect {
                kind: EffectKind::Blur { radius: 150.0 * k },
                ellipse: false,
                feather: 0.0,
            }),
            Affine2::rect([200.0 * k, 20.0 * k], [400.0 * k, 40.0 * k], 0.0),
        );
        let size = [(400.0 * k) as u32, (40.0 * k) as u32];
        let layers = vec![half(100.0, WHITE), half(300.0, BLACK), blur];
        render(&ctx, &mut c, &scene(size, BLACK, layers))
    };
    let small = draw(1.0);
    let large = draw(2.0);
    for x in [60, 120, 170, 200, 230, 260, 300, 340] {
        let a = small.px(x, 20)[0] as i32;
        let b = large.px(2 * x, 40)[0] as i32;
        assert!((a - b).abs() <= 3, "x = {x}: {a} at 1×, {b} at 2×");
    }
    // A gaussian of sigma 50: 30 px beyond the edge is about 27 % grey.
    let v = small.px(230, 20)[0] as i32;
    assert!((60..=80).contains(&v), "blurred: {v}");
}
