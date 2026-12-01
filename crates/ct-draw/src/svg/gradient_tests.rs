use super::*;
use ct_model::svg::{
    SvgFill, SvgGradient, SvgGradientSpread, SvgGradientStop, SvgLinearGradient, SvgOpacityGroup,
    SvgStroke,
};

fn linear_mut(gradient: &mut SvgGradient) -> &mut SvgLinearGradient {
    match gradient {
        SvgGradient::Linear(value) => value,
        SvgGradient::Radial(_) => panic!("linear fixture"),
    }
}

fn gradient(start: [f64; 2], end: [f64; 2]) -> SvgLinearGradient {
    SvgLinearGradient {
        start,
        end,
        spread: Default::default(),
        stops: vec![
            SvgGradientStop {
                opacity: None,
                offset: 0.0,
                original: [255, 0, 0, 255],
                override_color: None,
            },
            SvgGradientStop {
                opacity: None,
                offset: 1.0,
                original: [0, 0, 255, 255],
                override_color: None,
            },
        ],
    }
}
fn gradient_paint(index: usize, opacity: f32) -> SvgPaint {
    SvgPaint {
        original: [255; 4],
        override_color: None,
        opacity,
        gradient: Some(index),
    }
}
fn rectangle() -> Vec<SvgCommand> {
    vec![
        SvgCommand::Move([0.0, 0.0]),
        SvgCommand::Line([20.0, 0.0]),
        SvgCommand::Line([20.0, 4.0]),
        SvgCommand::Line([0.0, 4.0]),
        SvgCommand::Close,
    ]
}
fn pixel(raster: &Raster, x: u32, y: u32, expected: [u8; 4]) {
    let actual = raster.pixel(x, y);
    assert!(
        actual
            .into_iter()
            .zip(expected)
            .all(|(a, b)| a.abs_diff(b) <= 1),
        "{x},{y}: {actual:?}, expected{expected:?}"
    );
}

#[test]
fn gradient_fill_stroke_srgb_pad_shape_transform_dash_and_once_group_alpha_literals() {
    let mut art = SvgArtwork {
        clip_rects: Vec::new(),
        name: "Local gradient literals".into(),
        viewport: [24, 28],
        gradients: vec![gradient([0.5, 0.0], [16.5, 0.0]).into()],
        opacity_groups: vec![SvgOpacityGroup {
            first_shape: 0,
            end_shape: 1,
            opacity: 0.5,
        }],
        shapes: vec![SvgShape {
            path: rectangle(),
            transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            fill: Some(SvgFill {
                paint: gradient_paint(0, 0.5),
                even_odd: false,
            }),
            stroke: None,
        }],
    };
    let raster = rasterize(&art, [24, 28]).unwrap();
    for (x, expected) in [
        (0, [64, 0, 0, 64]),
        (4, [48, 0, 16, 64]),
        (8, [32, 0, 32, 64]),
        (12, [16, 0, 48, 64]),
        (18, [0, 0, 64, 64]),
    ] {
        pixel(&raster, x, 2, expected);
    }
    let doubled = rasterize(&art, [48, 56]).unwrap();
    pixel(&doubled, 8, 4, [49, 0, 15, 64]);
    art.opacity_groups.clear();
    art.shapes[0].fill.as_mut().unwrap().paint.opacity = 1.0;
    art.shapes[0].transform = [0.0, 1.0, -1.0, 0.0, 8.0, 2.0];
    art.gradients.push(gradient([1.5, 0.0], [17.5, 0.0]).into());
    art.shapes.push(SvgShape {
        path: vec![
            SvgCommand::Move([1.0, 26.0]),
            SvgCommand::Line([21.0, 26.0]),
        ],
        transform: [1.0, 0.0, 0.0, 1.0, 1.0, 0.0],
        fill: None,
        stroke: Some(SvgStroke {
            paint: gradient_paint(1, 1.0),
            width: 2.0,
            cap: SvgCap::Butt,
            join: SvgJoin::Miter,
            miter_limit: 4.0,
            dash: Some(ct_model::svg::SvgDash::new(&[4.0, 4.0], 0.0).unwrap()),
        }),
    });
    let raster = rasterize(&art, [24, 28]).unwrap();
    pixel(&raster, 6, 6, [191, 0, 64, 255]);
    pixel(&raster, 6, 10, [128, 0, 128, 255]);
    pixel(&raster, 6, 14, [64, 0, 191, 255]);
    pixel(&raster, 2, 6, [0; 4]);
    pixel(&raster, 3, 26, [239, 0, 16, 255]);
    pixel(&raster, 7, 26, [0; 4]);
    pixel(&raster, 11, 26, [112, 0, 143, 255]);
    // Independent stop edit never changes the other paint's owned gradient.
    art.gradients[0].stops_mut()[0].override_color = Some([0, 255, 0, 255]);
    let changed = rasterize(&art, [24, 28]).unwrap();
    pixel(&changed, 6, 6, [0, 191, 64, 255]);
    pixel(&changed, 3, 26, [239, 0, 16, 255]);
    art.gradients[0].stops_mut()[0].override_color = None;
    assert_eq!(rasterize(&art, [24, 28]).unwrap().rgba, raster.rgba);
}

#[test]
fn minimum_axis_uses_real_linear_shader_and_survives_worst_viewport_without_solid_fallback() {
    let mut art = SvgArtwork {
        clip_rects: Vec::new(),
        name: "Minimum admitted gradient axis".into(),
        viewport: [4, 10],
        gradients: vec![gradient([0.0, 0.0], [1e-6, 0.0]).into()],
        opacity_groups: Vec::new(),
        shapes: vec![SvgShape {
            path: vec![
                SvgCommand::Move([0.0, 0.0]),
                SvgCommand::Line([4e-6, 0.0]),
                SvgCommand::Line([4e-6, 1e-5]),
                SvgCommand::Line([0.0, 1e-5]),
                SvgCommand::Close,
            ],
            transform: [1e6, 0.0, 0.0, 1e6, 0.0, 0.0],
            fill: Some(SvgFill {
                paint: gradient_paint(0, 1.0),
                even_odd: false,
            }),
            stroke: None,
        }],
    };
    art.validate().unwrap();
    let fill = gradient::paint(
        gradient_paint(0, 1.0),
        &art.gradients,
        Transform::from_scale(1e6, 1e6),
    )
    .unwrap();
    assert!(
        matches!(fill.shader, tiny_skia::Shader::LinearGradient(_)),
        "never the short physical-axis solid fallback"
    );
    let raster = rasterize(&art, [4, 10]).unwrap();
    pixel(&raster, 0, 5, [128, 0, 128, 255]);
    pixel(&raster, 1, 5, [0, 0, 255, 255]);
    art.viewport = [8192, 8192];
    art.shapes[0].transform = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    art.validate().unwrap();
    let fill = gradient::paint(
        gradient_paint(0, 1.0),
        &art.gradients,
        Transform::from_scale(1.0 / 8192.0, 1.0 / 8192.0),
    )
    .unwrap();
    assert!(matches!(fill.shader, tiny_skia::Shader::LinearGradient(_)));
    assert!(rasterize(&art, [1, 1]).is_some());
    linear_mut(&mut art.gradients[0]).end = [0.999e-6, 0.0];
    assert!(art.validate().is_err());
    assert!(rasterize(&art, [1, 1]).is_none());
    linear_mut(&mut art.gradients[0]).end = [1e-6, 0.0];
    for transform in [
        [0.0; 6],
        [1.0, 1.0, 1.0, 1.0 + 1e-8, 0.0, 0.0],
        [1.0, 1.0, 1.0, 1.0 + 1e-6, 0.0, 0.0],
    ] {
        art.shapes[0].transform = transform;
        assert!(art.validate().is_err());
        assert!(rasterize(&art, [1, 1]).is_none());
    }
}

#[test]
fn gradient_spread_repeat_reflect_negative_positive_periods_reversed_axis_and_rotation_literals() {
    let mut art = SvgArtwork {
        clip_rects: Vec::new(),
        name: "Bounded spread literals".into(),
        viewport: [32, 4],
        gradients: vec![gradient([8.5, 0.0], [16.5, 0.0]).into()],
        opacity_groups: Vec::new(),
        shapes: vec![SvgShape {
            path: vec![
                SvgCommand::Move([0.0, 0.0]),
                SvgCommand::Line([32.0, 0.0]),
                SvgCommand::Line([32.0, 4.0]),
                SvgCommand::Line([0.0, 4.0]),
                SvgCommand::Close,
            ],
            transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            fill: Some(SvgFill {
                paint: gradient_paint(0, 1.0),
                even_odd: false,
            }),
            stroke: None,
        }],
    };
    // Pixel centers give t=(x-8)/8. These fixed component colors intentionally
    // cover the two sides of the axis, exact period boundaries and interiors.
    for (spread, samples) in [
        (
            SvgGradientSpread::Pad,
            vec![
                (0, [255, 0, 0, 255]),
                (4, [255, 0, 0, 255]),
                (8, [255, 0, 0, 255]),
                (10, [191, 0, 64, 255]),
                (12, [128, 0, 128, 255]),
                (14, [64, 0, 191, 255]),
                (16, [0, 0, 255, 255]),
                (20, [0, 0, 255, 255]),
                (24, [0, 0, 255, 255]),
                (30, [0, 0, 255, 255]),
            ],
        ),
        (
            SvgGradientSpread::Repeat,
            vec![
                (0, [255, 0, 0, 255]),
                (2, [191, 0, 64, 255]),
                (4, [128, 0, 128, 255]),
                (6, [64, 0, 191, 255]),
                (8, [255, 0, 0, 255]),
                (10, [191, 0, 64, 255]),
                (12, [128, 0, 128, 255]),
                (14, [64, 0, 191, 255]),
                (16, [255, 0, 0, 255]),
                (18, [191, 0, 64, 255]),
                (20, [128, 0, 128, 255]),
                (22, [64, 0, 191, 255]),
                (24, [255, 0, 0, 255]),
                (26, [191, 0, 64, 255]),
                (28, [128, 0, 128, 255]),
                (30, [64, 0, 191, 255]),
            ],
        ),
        (
            SvgGradientSpread::Reflect,
            vec![
                (0, [0, 0, 255, 255]),
                (2, [64, 0, 191, 255]),
                (4, [128, 0, 128, 255]),
                (6, [191, 0, 64, 255]),
                (8, [255, 0, 0, 255]),
                (10, [191, 0, 64, 255]),
                (12, [128, 0, 128, 255]),
                (14, [64, 0, 191, 255]),
                (16, [0, 0, 255, 255]),
                (18, [64, 0, 191, 255]),
                (20, [128, 0, 128, 255]),
                (22, [191, 0, 64, 255]),
                (24, [255, 0, 0, 255]),
                (26, [191, 0, 64, 255]),
                (28, [128, 0, 128, 255]),
                (30, [64, 0, 191, 255]),
            ],
        ),
    ] {
        linear_mut(&mut art.gradients[0]).spread = spread;
        let raster = rasterize(&art, [32, 4]).unwrap();
        for (x, rgba) in &samples {
            pixel(&raster, *x, 2, *rgba);
        }
        // Same local axis and geometry, rotated into a vertical viewport.
        let mut rotated = art.clone();
        rotated.viewport = [12, 40];
        rotated.shapes[0].transform = [0.0, 1.0, -1.0, 0.0, 8.0, 2.0];
        let raster = rasterize(&rotated, [12, 40]).unwrap();
        for (x, rgba) in &samples {
            pixel(&raster, 6, *x + 2, *rgba);
        }
    }
    linear_mut(&mut art.gradients[0]).start = [16.5, 0.0];
    linear_mut(&mut art.gradients[0]).end = [8.5, 0.0];
    // Reversal gives t=(16-x)/8; Repeat and Reflect retain their own negative
    // period meaning rather than applying a clamp or reversing sampled pixels.
    for (spread, samples) in [
        (
            SvgGradientSpread::Repeat,
            vec![
                (0, [255, 0, 0, 255]),
                (4, [128, 0, 128, 255]),
                (8, [255, 0, 0, 255]),
                (10, [64, 0, 191, 255]),
                (14, [191, 0, 64, 255]),
                (16, [255, 0, 0, 255]),
                (18, [64, 0, 191, 255]),
                (22, [191, 0, 64, 255]),
                (24, [255, 0, 0, 255]),
                (30, [191, 0, 64, 255]),
            ],
        ),
        (
            SvgGradientSpread::Reflect,
            vec![
                (0, [255, 0, 0, 255]),
                (4, [128, 0, 128, 255]),
                (8, [0, 0, 255, 255]),
                (10, [64, 0, 191, 255]),
                (14, [191, 0, 64, 255]),
                (16, [255, 0, 0, 255]),
                (18, [191, 0, 64, 255]),
                (22, [64, 0, 191, 255]),
                (24, [0, 0, 255, 255]),
                (30, [191, 0, 64, 255]),
            ],
        ),
    ] {
        linear_mut(&mut art.gradients[0]).spread = spread;
        let raster = rasterize(&art, [32, 4]).unwrap();
        for (x, rgba) in samples {
            pixel(&raster, x, 2, rgba);
        }
    }
}
