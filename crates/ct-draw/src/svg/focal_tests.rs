//! Point-circle ray reference, independent of model/TinySkia shader sampling.
use super::*;
use ct_model::svg::{
    SvgFill, SvgGradient, SvgGradientSpread, SvgGradientStop, SvgOpacityGroup, SvgRadialGradient,
};

fn artwork() -> SvgArtwork {
    SvgArtwork {
        clip_rects: Vec::new(),
        name: "Generated focal pixels".into(),
        viewport: [80, 64],
        opacity_groups: Vec::new(),
        gradients: vec![
            SvgRadialGradient {
                center: [40.0, 32.0],
                radius: 32.0,
                focal: Some([32.0, 32.0]),
                spread: SvgGradientSpread::Pad,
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
            .into(),
        ],
        shapes: vec![SvgShape {
            path: vec![
                SvgCommand::Move([0.0, 0.0]),
                SvgCommand::Line([80.0, 0.0]),
                SvgCommand::Line([80.0, 64.0]),
                SvgCommand::Line([0.0, 64.0]),
                SvgCommand::Close,
            ],
            transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            fill: Some(SvgFill {
                paint: SvgPaint {
                    original: [255; 4],
                    override_color: None,
                    opacity: 1.0,
                    gradient: Some(0),
                },
                even_odd: false,
            }),
            stroke: None,
        }],
    }
}
fn parameter(point: [f64; 2]) -> f64 {
    // F=[32,32], C=[40,32], R=32. Expand |P-F-t(C-F)|^2=(tR)^2,
    // giving960*t^2+16*(Px-32)*t-|P-F|^2=0. The inside-focus
    // profile has one nonnegative root; no production sampling helper is used.
    let [x, y] = [point[0] - 32.0, point[1] - 32.0];
    let dot = 8.0 * x;
    (-dot + (dot * dot + 960.0 * (x * x + y * y)).sqrt()) / 960.0
}
fn color(point: [f64; 2], spread: SvgGradientSpread, green: bool, alpha: f64) -> [u8; 4] {
    let t = parameter(point);
    let t = match spread {
        SvgGradientSpread::Pad => t.clamp(0.0, 1.0),
        SvgGradientSpread::Repeat => t.rem_euclid(1.0),
        SvgGradientSpread::Reflect => {
            let phase = t.rem_euclid(2.0);
            if phase > 1.0 { 2.0 - phase } else { phase }
        }
    };
    let first = (255.0 * (1.0 - t) * alpha).round() as u8;
    [
        if green { 0 } else { first },
        if green { first } else { 0 },
        (255.0 * t * alpha).round() as u8,
        (255.0 * alpha).round() as u8,
    ]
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
fn focal_ray_circle_fill_spread_override_affine_opacity_and_no_concentric_fallback() {
    for (point, expected) in [
        ([32.0, 32.0], 0.0),
        ([40.0, 32.0], 0.2),
        ([48.0, 32.0], 0.4),
        ([20.0, 32.0], 0.5),
        ([8.0, 32.0], 1.0),
        ([72.0, 32.0], 1.0),
    ] {
        assert!((parameter(point) - expected).abs() < 1e-12);
    }
    let mut art = artwork();
    art.validate().unwrap();
    let original = art.clone();
    let raster = rasterize(&art, [80, 64]).unwrap();
    for (x, y) in [
        (8, 31),
        (16, 31),
        (31, 31),
        (40, 31),
        (56, 31),
        (72, 31),
        (40, 56),
    ] {
        pixel(
            &raster,
            x,
            y,
            color(
                [f64::from(x) + 0.5, f64::from(y) + 0.5],
                SvgGradientSpread::Pad,
                false,
                1.0,
            ),
        );
    }
    art.gradients[0].stops_mut()[0].override_color = Some([0, 255, 0, 255]);
    let edited = rasterize(&art, [80, 64]).unwrap();
    pixel(
        &edited,
        40,
        31,
        color([40.5, 31.5], SvgGradientSpread::Pad, true, 1.0),
    );
    art.gradients[0].stops_mut()[0].override_color = None;
    assert_eq!(art, original);
    assert_eq!(rasterize(&art, [80, 64]).unwrap().rgba, raster.rgba);
    for spread in [
        SvgGradientSpread::Pad,
        SvgGradientSpread::Repeat,
        SvgGradientSpread::Reflect,
    ] {
        let SvgGradient::Radial(radial) = &mut art.gradients[0] else {
            panic!()
        };
        radial.spread = spread;
        let raster = rasterize(&art, [80, 64]).unwrap();
        pixel(&raster, 79, 31, color([79.5, 31.5], spread, false, 1.0));
    }
    let SvgGradient::Radial(radial) = &mut art.gradients[0] else {
        panic!()
    };
    radial.spread = SvgGradientSpread::Pad;
    art.shapes[0].transform = [0.5, 0.0, 0.0, 0.75, 12.0, 4.0];
    art.shapes[0].fill.as_mut().unwrap().paint.opacity = 0.5;
    art.opacity_groups = vec![SvgOpacityGroup {
        first_shape: 0,
        end_shape: 1,
        opacity: 0.5,
    }];
    let raster = rasterize(&art, [80, 64]).unwrap();
    assert_eq!(raster.pixel(4, 4), [0; 4]);
    for (x, y) in [(24, 20), (32, 28), (40, 36)] {
        let point = [
            (f64::from(x) + 0.5 - 12.0) / 0.5,
            (f64::from(y) + 0.5 - 4.0) / 0.75,
        ];
        pixel(
            &raster,
            x,
            y,
            color(point, SvgGradientSpread::Pad, false, 0.25),
        );
    }
    let mut concentric = original.clone();
    let SvgGradient::Radial(radial) = &mut concentric.gradients[0] else {
        panic!()
    };
    radial.focal = None;
    let old = rasterize(&concentric, [80, 64]).unwrap();
    let SvgGradient::Radial(radial) = &mut concentric.gradients[0] else {
        panic!()
    };
    radial.focal = Some(radial.center);
    assert_eq!(rasterize(&concentric, [80, 64]).unwrap().rgba, old.rgba);
    let mut boundary = original;
    let paint = boundary.shapes[0].fill.unwrap().paint;
    let threshold = 1.0_f32 / 4096.0;
    for length in [0.75_f32, f32::from_bits(threshold.to_bits() + 1)] {
        let SvgGradient::Radial(radial) = &mut boundary.gradients[0] else {
            panic!()
        };
        radial.center = [0.0, 0.0];
        radial.radius = 1.0;
        radial.focal = Some([f64::from(length), 0.0]);
        boundary.validate().unwrap();
        let shader =
            super::gradient::paint(paint, &boundary.gradients, tiny_skia::Transform::identity())
                .unwrap()
                .shader;
        assert!(
            matches!(shader, tiny_skia::Shader::RadialGradient(_)),
            "admitted focus retains the actual radial shader"
        );
    }
    let SvgGradient::Radial(radial) = &mut boundary.gradients[0] else {
        panic!()
    };
    radial.focal = Some([f64::from(threshold), 0.0]);
    assert!(boundary.validate().is_err());
    assert!(
        super::gradient::paint(paint, &boundary.gradients, tiny_skia::Transform::identity())
            .is_none()
    );
    assert!(rasterize(&boundary, [80, 64]).is_none());
}
