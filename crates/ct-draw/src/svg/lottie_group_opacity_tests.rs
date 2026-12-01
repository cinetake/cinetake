use super::*;
use ct_model::lottie::LottieTrack;
use ct_model::{Clip, ClipSource, FrameRate, Speed, Time};
use serde_json::json;
use std::sync::Arc;

fn artwork() -> LottieArtwork {
    let leaf = |x, color| {
        json!({"ty":"gr","it":[
            {"ty":"rc","p":{"a":0,"k":[x,8]},"s":{"a":0,"k":[12,12]},"r":{"a":0,"k":0}},
            {"ty":"fl","c":{"a":0,"k":color},"o":{"a":0,"k":100}}
        ]})
    };
    let source = json!({"v":"5.12.2","w":32,"h":16,"ip":0,"op":20,"fr":10,"layers":[{
        "ty":4,"ip":0,"op":20,"ks":{},"shapes":[{"ty":"gr","it":[leaf(18,[0,0,1,1]),leaf(10,[1,0,0,1]),{"ty":"tr","o":{"a":0,"k":50}}]}]
    }]});
    crate::lottie_import::parse_lottie(
        "Once-composited children",
        &serde_json::to_vec(&source).unwrap(),
    )
    .unwrap()
}
fn pixel(raster: &Raster, x: u32, expected: [u8; 4]) {
    let actual = raster.pixel(x, 8);
    assert!(
        actual
            .into_iter()
            .zip(expected)
            .all(|(a, b)| a.abs_diff(b) <= 1),
        "x={x}: {actual:?}, expected{expected:?}"
    );
}

#[test]
fn group_alpha_composites_overlapping_children_once_then_layer_alpha() {
    let mut art = artwork();
    let raster = rasterize_lottie(&art, 0, [32, 16]).unwrap();
    pixel(&raster, 6, [128, 0, 0, 128]);
    pixel(&raster, 14, [0, 0, 128, 128]);
    pixel(&raster, 22, [0, 0, 128, 128]);
    pixel(&raster, 28, [0; 4]);
    art.layers[0].opacity = LottieTrack::Static(50.0);
    let raster = rasterize_lottie(&art, 0, [32, 16]).unwrap();
    pixel(&raster, 6, [64, 0, 0, 64]);
    pixel(&raster, 14, [0, 0, 64, 64]);
    // Per-paint multiplication would leave red in this overlap. Group alpha
    // instead attenuates the opaque blue child-composite only once.
    assert_eq!(raster.pixel(14, 8)[0], 0);
    art.layers[0].opacity_groups[0].opacity = 0.0;
    assert!(
        rasterize_lottie(&art, 0, [32, 16])
            .unwrap()
            .rgba
            .iter()
            .all(|b| *b == 0)
    );
}

#[test]
fn sibling_groups_reuse_a_cleared_surface_and_invalid_ranges_refuse_before_render() {
    let mut art = artwork();
    let layer = &mut art.layers[0];
    layer.opacity_groups = vec![
        ct_model::lottie::LottieOpacityGroup {
            first_shape: 0,
            end_shape: 1,
            opacity: 50.0,
            opacity_track: None,
        },
        ct_model::lottie::LottieOpacityGroup {
            first_shape: 1,
            end_shape: 2,
            opacity: 50.0,
            opacity_track: None,
        },
    ];
    let raster = rasterize_lottie(&art, 0, [32, 16]).unwrap();
    pixel(&raster, 6, [128, 0, 0, 128]);
    pixel(&raster, 14, [64, 0, 128, 192]);
    pixel(&raster, 22, [0, 0, 128, 128]);
    // At x6 the second scratch is empty: it must not redraw stale red from
    // the first group. Changing the second group to zero preserves that fact.
    art.layers[0].opacity_groups[1].opacity = 0.0;
    let raster = rasterize_lottie(&art, 0, [32, 16]).unwrap();
    pixel(&raster, 6, [128, 0, 0, 128]);
    pixel(&raster, 22, [0; 4]);
    art.layers[0].opacity_groups[1].first_shape = 0;
    assert!(rasterize_lottie(&art, 0, [32, 16]).is_none());
}

#[test]
fn group_layer_rgb_and_override_alpha_keep_trimmed_double_speed_source_clocks() {
    let mut art = artwork();
    art.frame_rate = FrameRate::new(5, 2);
    art.in_frame = 10;
    art.out_frame = 15;
    let layer = &mut art.layers[0];
    layer.in_frame = 10.0;
    layer.out_frame = 15.0;
    layer.opacity = LottieTrack::Static(50.0);
    layer.paint_tracks.push(ct_model::lottie::LottiePaintTrack {
        shape: 1,
        stroke: false,
        color: LottieTrack::Keyframes(vec![
            ct_model::lottie::LottieKey {
                frame: 10.0,
                value: [0.0, 0.0, 1.0],
                easing: ct_model::lottie::LottieEase::Linear,
            },
            ct_model::lottie::LottieKey {
                frame: 14.0,
                value: [0.0, 1.0, 0.0],
                easing: ct_model::lottie::LottieEase::Hold,
            },
        ]),
    });
    let mut clip = Clip::new(
        Time::from_millis(1000),
        Time::from_millis(800),
        ClipSource::Lottie(Arc::new(art.clone())),
        Time::from_millis(400),
        Some(Time::from_millis(2000)),
    );
    clip.speed = Speed::from_factor(2.0);
    for (at, frame, expected) in [
        (Time::from_millis(1000), 11, [0, 16, 48, 64]),
        (Time::from_millis(1200) - Time(1), 11, [0, 16, 48, 64]),
        (Time::from_millis(1200), 12, [0, 32, 32, 64]),
    ] {
        assert_eq!(art.frame_at(clip.source_time(at)), Some(frame));
        pixel(
            &rasterize_lottie(&art, frame, [32, 16]).unwrap(),
            14,
            expected,
        );
    }
    let authored = art.layers[0].paint_tracks.clone();
    art.layers[0].shapes[1]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = Some([200, 0, 0, 128]);
    // Paint alpha is applied before group and layer alpha, exposing red behind
    // the translucent override. It is never replaced with an opaque RGB sample.
    let raster = rasterize_lottie(&art, 11, [32, 16]).unwrap();
    pixel(&raster, 14, [57, 0, 0, 64]);
    art.layers[0].shapes[1]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = None;
    pixel(
        &rasterize_lottie(&art, 11, [32, 16]).unwrap(),
        14,
        [0, 16, 48, 64],
    );
    assert_eq!(art.layers[0].paint_tracks, authored);
}
