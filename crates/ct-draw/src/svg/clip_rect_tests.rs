//! Interior clipping literals for both paints, reused-mask lifetime and opacity.
use super::*;
use ct_model::svg::{SvgClipRect, SvgFill, SvgOpacityGroup, SvgStroke};

fn paint(color: [u8; 4]) -> SvgPaint {
    SvgPaint {
        original: color,
        override_color: None,
        opacity: 1.0,
        gradient: None,
    }
}
fn rectangle(left: f64, top: f64, right: f64, bottom: f64, color: [u8; 4]) -> SvgShape {
    SvgShape {
        path: vec![
            SvgCommand::Move([left, top]),
            SvgCommand::Line([right, top]),
            SvgCommand::Line([right, bottom]),
            SvgCommand::Line([left, bottom]),
            SvgCommand::Close,
        ],
        transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        fill: Some(SvgFill {
            paint: paint(color),
            even_odd: false,
        }),
        stroke: None,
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
fn rect_mask_clips_fill_stroke_follows_leaf_affine_and_never_leaks_or_multiplies_group_alpha() {
    let mut clipped = rectangle(0.0, 0.0, 24.0, 24.0, [255, 0, 0, 255]);
    clipped.transform = [1.0, 0.0, 0.0, 1.0, 8.0, 4.0];
    clipped.stroke = Some(SvgStroke {
        paint: paint([0, 0, 255, 255]),
        width: 8.0,
        cap: SvgCap::Butt,
        join: SvgJoin::Miter,
        miter_limit: 4.0,
        dash: None,
    });
    let mut outside = clipped.clone();
    outside.fill.as_mut().unwrap().paint = paint([255, 255, 0, 255]);
    outside.stroke = None;
    let mut art = SvgArtwork {
        name: "Generated leaf clipping".into(),
        viewport: [48, 32],
        gradients: Vec::new(),
        opacity_groups: Vec::new(),
        shapes: vec![
            clipped,
            rectangle(36.0, 4.0, 44.0, 12.0, [0, 255, 0, 255]),
            outside,
        ],
        clip_rects: vec![
            SvgClipRect {
                shape: 0,
                rect: [0.0, 4.0, 16.0, 16.0],
            },
            SvgClipRect {
                shape: 2,
                rect: [100.0, 100.0, 4.0, 4.0],
            },
        ],
    };
    let raster = rasterize(&art, [48, 32]).unwrap();
    pixel(&raster, 10, 16, [0, 0, 255, 255]);
    pixel(&raster, 20, 16, [255, 0, 0, 255]);
    for (x, y) in [(28, 16), (20, 5), (6, 16)] {
        assert_eq!(raster.pixel(x, y), [0; 4]);
    }
    pixel(&raster, 40, 8, [0, 255, 0, 255]); // Unclipped leaf must not reuse the prior mask.
    // The last clipped yellow leaf overlaps the first, but its rectangle is
    // wholly outside. Clearing/refilling the one mask keeps the original red.
    pixel(&raster, 20, 16, [255, 0, 0, 255]);
    art.shapes[0].fill.as_mut().unwrap().paint.opacity = 0.5;
    art.shapes[0].stroke.as_mut().unwrap().paint.opacity = 0.5;
    art.opacity_groups = vec![SvgOpacityGroup {
        first_shape: 0,
        end_shape: 1,
        opacity: 0.5,
    }];
    let raster = rasterize(&art, [48, 32]).unwrap();
    pixel(&raster, 10, 16, [32, 0, 64, 96]);
    pixel(&raster, 20, 16, [64, 0, 0, 64]);
    pixel(&raster, 40, 8, [0, 255, 0, 255]);
    for (x, y) in [(28, 16), (20, 5), (6, 16)] {
        assert_eq!(raster.pixel(x, y), [0; 4]);
    }
    // Nonuniform scale followed by a quarter-turn: (x,y)->(32-y,2+2*x).
    // The local clip becomes x12..28/y2..34 with the same paint placement.
    art.shapes[0].transform = [0.0, 2.0, -1.0, 0.0, 32.0, 2.0];
    let raster = rasterize(&art, [48, 32]).unwrap();
    pixel(&raster, 20, 6, [32, 0, 64, 96]);
    pixel(&raster, 20, 22, [64, 0, 0, 64]);
    assert_eq!(raster.pixel(10, 22), [0; 4]);
    pixel(&raster, 40, 8, [0, 255, 0, 255]);
}
