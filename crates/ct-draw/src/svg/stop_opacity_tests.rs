//! Literal nonpremultiplied RGBA interpolation, then paint/group compositing.
use super::*;
use ct_model::svg::{
    SvgFill, SvgGradientStop, SvgLinearGradient, SvgOpacityGroup, SvgRadialGradient,
};

fn stop(offset: f64, color: [u8; 4], opacity: f64) -> SvgGradientStop {
    SvgGradientStop {
        offset,
        original: color,
        override_color: None,
        opacity: Some(opacity),
    }
}
fn shape(index: usize, top: f64, bottom: f64) -> SvgShape {
    SvgShape {
        path: vec![
            SvgCommand::Move([0.0, top]),
            SvgCommand::Line([32.0, top]),
            SvgCommand::Line([32.0, bottom]),
            SvgCommand::Line([0.0, bottom]),
            SvgCommand::Close,
        ],
        transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        fill: Some(SvgFill {
            paint: SvgPaint {
                original: [255; 4],
                override_color: None,
                opacity: 1.0,
                gradient: Some(index),
            },
            even_odd: false,
        }),
        stroke: None,
    }
}
fn artwork() -> SvgArtwork {
    SvgArtwork {
        clip_rects: Vec::new(),
        name: "Generated literal stop alpha".into(),
        viewport: [32, 20],
        opacity_groups: Vec::new(),
        gradients: vec![
            SvgLinearGradient {
                start: [0.5, 0.0],
                end: [16.5, 0.0],
                spread: Default::default(),
                stops: vec![
                    stop(0.0, [255, 0, 0, 255], 0.0),
                    stop(1.0, [0, 0, 255, 255], 1.0),
                ],
            }
            .into(),
            SvgRadialGradient {
                center: [8.5, 16.5],
                radius: 8.0,
                focal: None,
                spread: Default::default(),
                stops: vec![
                    stop(0.0, [255, 0, 0, 255], 0.25),
                    stop(1.0, [0, 0, 255, 255], 0.75),
                ],
            }
            .into(),
        ],
        shapes: vec![shape(0, 0.0, 8.0), shape(1, 12.0, 20.0)],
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
fn stop_alpha_linear_radial_unpremultiplied_rgb_float_alpha_and_once_group_literals() {
    let mut art = artwork();
    art.validate().unwrap();
    let original = art.clone();
    let raster = rasterize(&art, [32, 20]).unwrap();
    // Linear t=0,.25,.5,.75,1: RGBA interpolate first, RGB*=alpha only after.
    // Premultiplying stop colors first would incorrectly remove red entirely.
    for (x, expected) in [
        (0, [0, 0, 0, 0]),
        (4, [48, 0, 16, 64]),
        (8, [64, 0, 64, 128]),
        (12, [48, 0, 143, 191]),
        (16, [0, 0, 255, 255]),
    ] {
        pixel(&raster, x, 4, expected);
    }
    // Concentric radius8 has t=0,.25,.5,.75,1 on this pixel-center row.
    for (x, expected) in [
        (8, [64, 0, 0, 64]),
        (10, [72, 0, 24, 96]),
        (12, [64, 0, 64, 128]),
        (14, [40, 0, 120, 159]),
        (16, [0, 0, 191, 191]),
    ] {
        pixel(&raster, x, 16, expected);
    }
    art.gradients[0].stops_mut()[0].override_color = Some([0, 255, 0, 255]);
    let edited = rasterize(&art, [32, 20]).unwrap();
    pixel(&edited, 8, 4, [0, 64, 64, 128]);
    pixel(&edited, 12, 16, [64, 0, 64, 128]);
    assert_eq!(art.gradients[0].stops()[0].opacity, Some(0.0));
    art.gradients[0].stops_mut()[0].override_color = None;
    assert_eq!(art, original);
    assert_eq!(rasterize(&art, [32, 20]).unwrap().rgba, raster.rgba);

    // Keep0.1/0.3 as f32 stop alphas. At exactly t=.5 the opaque-red channel
    // and alpha are0.2*255=51. Rounding each stop to u8 first would yield52.
    let mut scalar = art.clone();
    scalar.gradients[0].stops_mut()[0].opacity = Some(0.1);
    scalar.gradients[0].stops_mut()[1].opacity = Some(0.3);
    scalar.gradients[0].stops_mut()[1].original = [255, 0, 0, 255];
    assert_eq!(
        rasterize(&scalar, [32, 20]).unwrap().pixel(8, 4),
        [51, 0, 0, 51]
    );

    // Two half-paint-alpha children overlap in one half-opacity group. At t=.5,
    // each child is alpha.25; their composite is.4375, then group alpha=>.21875.
    // Multiplying the group alpha into each child first would instead give.234375.
    for shape in &mut art.shapes {
        shape.fill.as_mut().unwrap().paint.opacity = 0.5;
    }
    let mut duplicate = art.shapes[0].clone();
    duplicate.fill.as_mut().unwrap().paint.gradient = Some(2);
    art.shapes.insert(1, duplicate);
    art.gradients.push(art.gradients[0].clone());
    art.opacity_groups = vec![SvgOpacityGroup {
        first_shape: 0,
        end_shape: 2,
        opacity: 0.5,
    }];
    let combined = rasterize(&art, [32, 20]).unwrap();
    pixel(&combined, 8, 4, [28, 0, 28, 56]);
    pixel(&combined, 12, 16, [32, 0, 32, 64]);
    assert_eq!(combined.pixel(8, 10), [0; 4]);
    // Explicit opacity1 retains the old opaque draw result; old None remains
    // byte/pixel-identical through the unchanged old constructor path.
    let mut old = original;
    for gradient in &mut old.gradients {
        for stop in gradient.stops_mut() {
            stop.opacity = None;
        }
    }
    let old_raster = rasterize(&old, [32, 20]).unwrap();
    for gradient in &mut old.gradients {
        for stop in gradient.stops_mut() {
            stop.opacity = Some(1.0);
        }
    }
    assert_eq!(rasterize(&old, [32, 20]).unwrap().rgba, old_raster.rgba);
}
