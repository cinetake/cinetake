//! Literal concentric distance/r colors through the shared CPU raster path.
use super::*;
use ct_model::svg::{
    SvgFill, SvgGradient, SvgGradientSpread, SvgGradientStop, SvgOpacityGroup, SvgRadialGradient,
    SvgStroke,
};

fn gradient(y: f64) -> SvgRadialGradient {
    SvgRadialGradient {
        center: [8.5, y],
        focal: None,
        radius: 8.0,
        spread: Default::default(),
        stops: vec![
            SvgGradientStop {
                opacity: None,
                offset: 0.0,
                original: [0, 0, 0, 255],
                override_color: None,
            },
            SvgGradientStop {
                opacity: None,
                offset: 1.0,
                original: [255; 4],
                override_color: None,
            },
        ],
    }
}
fn paint(index: usize) -> SvgPaint {
    SvgPaint {
        original: [255; 4],
        override_color: None,
        opacity: 1.0,
        gradient: Some(index),
    }
}
fn pixel(raster: &Raster, x: u32, y: u32, expected: [u8; 4]) {
    let actual = raster.pixel(x, y);
    assert!(
        actual
            .into_iter()
            .zip(expected)
            .all(|(a, b)| a.abs_diff(b) <= 1),
        "{x},{y}: {actual:?} vs {expected:?}"
    );
}

#[test]
fn radial_unit_shader_fill_stroke_spread_overrides_affine_and_once_opacity_literals() {
    let mut art = SvgArtwork {
        clip_rects: Vec::new(),
        name: "Generated radial pixels".into(),
        viewport: [32, 24],
        opacity_groups: Vec::new(),
        gradients: vec![gradient(8.5).into(), gradient(22.5).into()],
        shapes: vec![
            SvgShape {
                path: vec![
                    SvgCommand::Move([0.0, 0.0]),
                    SvgCommand::Line([32.0, 0.0]),
                    SvgCommand::Line([32.0, 24.0]),
                    SvgCommand::Line([0.0, 24.0]),
                    SvgCommand::Close,
                ],
                transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                fill: Some(SvgFill {
                    paint: paint(0),
                    even_odd: false,
                }),
                stroke: None,
            },
            SvgShape {
                path: vec![
                    SvgCommand::Move([2.0, 22.5]),
                    SvgCommand::Line([30.0, 22.5]),
                ],
                transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                fill: None,
                stroke: Some(SvgStroke {
                    paint: paint(1),
                    width: 2.0,
                    cap: SvgCap::Butt,
                    join: SvgJoin::Miter,
                    miter_limit: 4.0,
                    dash: None,
                }),
            },
        ],
    };
    let before = art.clone();
    let raster = rasterize(&art, [32, 24]).unwrap();
    for (x, value) in [(8, 0), (10, 64), (12, 128), (16, 255), (24, 255)] {
        pixel(&raster, x, 8, [value, value, value, 255]);
    }
    pixel(&raster, 8, 12, [128, 128, 128, 255]);
    pixel(&raster, 11, 12, [159, 159, 159, 255]);
    pixel(&raster, 8, 22, [0, 0, 0, 255]);
    pixel(&raster, 12, 22, [128, 128, 128, 255]);
    art.gradients[0].stops_mut()[0].override_color = Some([255, 0, 0, 255]);
    let edited = rasterize(&art, [32, 24]).unwrap();
    pixel(&edited, 8, 8, [255, 0, 0, 255]);
    pixel(&edited, 8, 22, [0, 0, 0, 255]);
    art.gradients[0].stops_mut()[0].override_color = None;
    assert_eq!(art, before);
    assert_eq!(rasterize(&art, [32, 24]).unwrap().rgba, raster.rgba);
    art.shapes.pop();
    art.gradients.pop();
    for (spread, at18, at24) in [
        (SvgGradientSpread::Pad, 255, 255),
        (SvgGradientSpread::Repeat, 64, 0),
        (SvgGradientSpread::Reflect, 191, 0),
    ] {
        let SvgGradient::Radial(radial) = &mut art.gradients[0] else {
            panic!()
        };
        radial.spread = spread;
        let raster = rasterize(&art, [32, 24]).unwrap();
        pixel(&raster, 18, 8, [at18, at18, at18, 255]);
        pixel(&raster, 24, 8, [at24, at24, at24, 255]);
    }
    let SvgGradient::Radial(radial) = &mut art.gradients[0] else {
        panic!()
    };
    radial.spread = SvgGradientSpread::Pad;
    art.viewport = [64, 24];
    art.shapes[0].transform = [2.0, 0.0, 0.0, 1.0, 0.5, 0.0];
    art.shapes[0].fill.as_mut().unwrap().paint.opacity = 0.5;
    art.opacity_groups = vec![SvgOpacityGroup {
        first_shape: 0,
        end_shape: 1,
        opacity: 0.5,
    }];
    let raster = rasterize(&art, [64, 24]).unwrap();
    pixel(&raster, 17, 8, [0, 0, 0, 64]);
    pixel(&raster, 25, 8, [32, 32, 32, 64]);
    pixel(&raster, 17, 12, [32, 32, 32, 64]);
    pixel(&raster, 33, 8, [64, 64, 64, 64]);
    let mut tiny = art.clone();
    tiny.opacity_groups.clear();
    tiny.shapes[0].transform = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    tiny.viewport = [8192, 8192];
    let SvgGradient::Radial(radial) = &mut tiny.gradients[0] else {
        panic!()
    };
    radial.center = [0.0; 2];
    radial.radius = 0.126;
    tiny.validate().unwrap();
    let shader = super::gradient::paint(
        paint(0),
        &tiny.gradients,
        tiny_skia::Transform::from_scale(1.0 / 8192.0, 1.0 / 8192.0),
    )
    .unwrap()
    .shader;
    assert!(
        matches!(shader, tiny_skia::Shader::RadialGradient(_)),
        "unit0/1 never becomes a solid/None fallback"
    );
    assert!(rasterize(&tiny, [1, 1]).is_some());
    let SvgGradient::Radial(radial) = &mut tiny.gradients[0] else {
        panic!()
    };
    radial.radius = 0.125;
    assert!(tiny.validate().is_err());
    assert!(rasterize(&tiny, [1, 1]).is_none());
}
