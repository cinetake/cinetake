use super::*;
use ct_model::lottie::{LottieEase, LottieKey, LottiePaintOpacityTrack, LottieTrack};
use ct_model::{Clip, ClipSource, Speed, Time};
use serde_json::json;
use std::sync::Arc;

#[test]
fn animated_group_opacity_once_composites_overlap_and_keeps_paints_static_sibling_trim2x() {
    let leaf = |x, color| json!({"ty":"gr","it":[{"ty":"rc","p":{"a":0,"k":[x,8]},"s":{"a":0,"k":[12,12]},"r":{"a":0,"k":0}},{"ty":"fl","c":color,"o":{"a":0,"k":100}}]});
    let blue = json!({"a":1,"k":[{"t":0,"s":[0,0,1],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[0,1,0]}]});
    let mut red = leaf(10, json!({"a":0,"k":[1,0,0,1]}));
    red["it"]
        .as_array_mut()
        .unwrap()
        .push(json!({"ty":"tr","p":{"a":0,"k":[1,0]}}));
    let source = json!({"v":"5.12.2","w":32,"h":16,"ip":0,"op":20,"fr":10,"layers":[{"ty":4,"ip":0,"op":20,"ks":{"o":{"a":0,"k":50}},"shapes":[
        {"ty":"gr","it":[leaf(18,blue),red,{"ty":"tr","o":{"a":1,"k":[{"t":0,"s":[0],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[100]}]}}]},
        {"ty":"gr","it":[{"ty":"rc","p":{"a":0,"k":[29,2]},"s":{"a":0,"k":[4,4]},"r":{"a":0,"k":0}},{"ty":"fl","c":{"a":0,"k":[0,1,0,1]}},{"ty":"tr","o":{"a":0,"k":25}}]}
    ]}]});
    let mut art = crate::lottie_import::parse_lottie(
        "Animated composite opacity",
        &serde_json::to_vec(&source).unwrap(),
    )
    .unwrap();
    assert_eq!(art.layers[0].opacity_groups.len(), 2);
    assert_eq!(
        (
            art.layers[0].opacity_groups[1].first_shape,
            art.layers[0].opacity_groups[1].end_shape
        ),
        (1, 3)
    );
    let pixel = |raster: &Raster, x, y, expected: [u8; 4]| {
        let actual = raster.pixel(x, y);
        assert!(
            actual
                .into_iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 1),
            "{x},{y}: {actual:?}, expected{expected:?}"
        );
    };
    for (frame, red, front) in [
        (0, [0; 4], [0; 4]),
        (5, [64, 0, 0, 64], [0, 32, 32, 64]),
        (10, [128, 0, 0, 128], [0, 128, 0, 128]),
    ] {
        let raster = rasterize_lottie(&art, frame, [32, 16]).unwrap();
        pixel(&raster, 6, 8, red);
        pixel(&raster, 14, 8, front);
        pixel(&raster, 22, 8, front);
        pixel(&raster, 29, 2, [0, 32, 0, 32]);
        assert_eq!(
            raster.pixel(14, 8)[0],
            0,
            "once-composite overlap never leaks underlying red"
        );
    }
    let groups = art.layers[0].opacity_groups.clone();
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(600),
        ClipSource::Lottie(Arc::new(art.clone())),
        Time::from_millis(400),
        Some(Time::from_seconds(2.0)),
    );
    clip.speed = Speed::from_factor(2.0);
    for (millis, frame) in [(50, 5), (300, 10)] {
        assert_eq!(
            art.frame_at(clip.source_time(Time::from_millis(millis))),
            Some(frame)
        );
    }
    art.layers[0].shapes[2]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = Some([200, 20, 0, 128]);
    pixel(
        &rasterize_lottie(&art, 5, [32, 16]).unwrap(),
        22,
        8,
        [25, 3, 0, 32],
    );
    art.layers[0].shapes[2]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = None;
    pixel(
        &rasterize_lottie(&art, 5, [32, 16]).unwrap(),
        14,
        8,
        [0, 32, 32, 64],
    );
    art.layers[0]
        .paint_opacity_tracks
        .push(LottiePaintOpacityTrack {
            shape: 2,
            stroke: false,
            opacity: LottieTrack::Keyframes(vec![
                LottieKey {
                    frame: 0.0,
                    value: 100.0,
                    easing: LottieEase::Linear,
                },
                LottieKey {
                    frame: 10.0,
                    value: 50.0,
                    easing: LottieEase::Hold,
                },
            ]),
        });
    let raster = rasterize_lottie(&art, 5, [32, 16]).unwrap();
    pixel(&raster, 14, 8, [16, 24, 24, 64]);
    pixel(&raster, 22, 8, [0, 24, 24, 48]);
    assert_eq!(art.layers[0].opacity_groups, groups);
}
