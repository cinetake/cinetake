use super::*;
use ct_model::lottie::{LottieEase, LottieKey, LottieTrack};
use ct_model::{FrameRate, Time};
use serde_json::json;

fn artwork() -> LottieArtwork {
    let group = |x: u32, color: [u8; 4]| {
        json!({"ty":"gr","it":[
            {"ty":"rc","p":{"a":0,"k":[x,4]},"s":{"a":0,"k":[8,8]},"r":{"a":0,"k":0}},
            {"ty":"fl","c":{"a":0,"k":color},"o":{"a":0,"k":100}}
        ]})
    };
    let source = json!({"v":"5.12.2","w":16,"h":8,"ip":0,"op":60,"fr":30,"layers":[{
        "ty":4,"ip":0,"op":60,"ks":{"o":{"a":0,"k":50}},
        // Lottie ordering is front-to-back; the importer reverses it.
        "shapes":[group(10,[0,1,0,1]),group(6,[1,0,0,1])]
    }]});
    crate::lottie_import::parse_lottie("Opacity overlap", &serde_json::to_vec(&source).unwrap())
        .unwrap()
}

fn pixel(raster: &Raster, x: u32, expected: [u8; 4]) {
    let actual = raster.pixel(x, 4);
    assert!(
        actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
        "x={x}: {actual:?}, expected {expected:?}"
    );
}

#[test]
fn layer_alpha_applies_once_after_overlapping_shapes_and_over_prior_layers() {
    let mut art = artwork();
    let raster = rasterize_lottie(&art, 0, [16, 8]).unwrap();
    pixel(&raster, 0, [0; 4]);
    pixel(&raster, 3, [128, 0, 0, 128]);
    pixel(&raster, 7, [0, 128, 0, 128]);
    pixel(&raster, 12, [0, 128, 0, 128]);

    let mut back = art.layers[0].clone();
    back.opacity = LottieTrack::Static(100.0);
    back.shapes.truncate(1);
    // The authored red rectangle spans x=2..10. Expand it to fill the viewport.
    back.shapes[0].transform = [2.0, 0.0, 0.0, 1.0, -4.0, 0.0];
    back.shapes[0].fill.as_mut().unwrap().paint.original = [0, 0, 255, 255];
    art.layers.insert(0, back);
    let raster = rasterize_lottie(&art, 0, [16, 8]).unwrap();
    pixel(&raster, 0, [0, 0, 255, 255]);
    pixel(&raster, 3, [128, 0, 127, 255]);
    pixel(&raster, 7, [0, 128, 127, 255]);
    pixel(&raster, 12, [0, 128, 127, 255]);
}

#[test]
fn fractional_layers_reuse_a_cleared_surface_and_keep_individual_paint_alpha() {
    let mut art = artwork();
    let mut front = art.layers[0].clone();
    front.shapes.remove(0);
    art.layers[0].shapes.truncate(1);
    art.layers.push(front);
    let raster = rasterize_lottie(&art, 0, [16, 8]).unwrap();
    pixel(&raster, 3, [128, 0, 0, 128]);
    pixel(&raster, 7, [64, 128, 0, 192]);
    pixel(&raster, 12, [0, 128, 0, 128]);

    art.layers.truncate(1);
    art.layers[0].shapes[0].fill.as_mut().unwrap().paint.opacity = 0.5;
    let raster = rasterize_lottie(&art, 0, [16, 8]).unwrap();
    pixel(&raster, 3, [64, 0, 0, 64]);
}

#[test]
fn opaque_path_is_byte_identical_and_zero_opacity_keeps_raster_bounds() {
    let mut art = artwork();
    art.layers[0].opacity = LottieTrack::Static(100.0);
    let svg = SvgArtwork {
        clip_rects: Vec::new(),
        gradients: Vec::new(),
        name: art.name.clone(),
        viewport: art.viewport,
        opacity_groups: Vec::new(),
        shapes: art.layers[0].shapes.clone(),
    };
    assert_eq!(
        rasterize_lottie(&art, 0, [16, 8]).unwrap().rgba,
        rasterize(&svg, [16, 8]).unwrap().rgba
    );
    art.layers[0].opacity = LottieTrack::Static(0.0);
    assert!(
        rasterize_lottie(&art, 0, [16, 8])
            .unwrap()
            .rgba
            .iter()
            .all(|&byte| byte == 0)
    );
    assert!(rasterize_lottie(&art, 0, [8193, 1]).is_none());
    assert!(rasterize_lottie(&art, 0, [8192, 8192]).is_none());
    assert!(rasterize_lottie(&art, 60, [16, 8]).is_none());
}

#[test]
fn animated_opacity_samples_the_authored_frame_grid_with_its_in_point() {
    let mut art = artwork();
    art.frame_rate = FrameRate::new(30_001, 1000);
    art.in_frame = -5;
    art.out_frame = 55;
    art.layers[0].in_frame = -5.0;
    art.layers[0].out_frame = 55.0;
    art.layers[0].opacity = LottieTrack::Keyframes(vec![
        LottieKey {
            frame: -5.0,
            value: 0.0,
            easing: LottieEase::Linear,
        },
        LottieKey {
            frame: 25.0,
            value: 100.0,
            easing: LottieEase::Linear,
        },
    ]);
    let edge = art.frame_rate.time_of_frame(15);
    for (time, frame, alpha) in [(edge - Time(1), 9, 119), (edge, 10, 128)] {
        assert_eq!(art.frame_at(time), Some(frame));
        let raster = rasterize_lottie(&art, art.frame_at(time).unwrap(), [16, 8]).unwrap();
        pixel(&raster, 7, [0, alpha, 0, alpha]);
    }
}
