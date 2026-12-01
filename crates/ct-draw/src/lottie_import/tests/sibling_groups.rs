use super::*;
use crate::svg::{lottie_group_motion_sample_valid, rasterize_lottie};
use ct_model::{Clip, ClipSource, Speed, Time};
use std::sync::Arc;

#[test]
fn lottie_sibling_groups_sample_independent_clocks_and_composite_in_shape_order() {
    let group = |color: [u8; 4], from_x: i32, to_x: i32, from_opacity: i32, to_opacity: i32| {
        json!({"ty":"gr","it":[
            {"ty":"rc","d":1,"p":{"a":0,"k":[3,3]},"s":{"a":0,"k":[4,4]},"r":{"a":0,"k":0}},
            {"ty":"fl","c":{"a":0,"k":color},"o":{"a":0,"k":100}},
            {"ty":"tr",
                "p":{"a":1,"k":[{"t":4,"s":[from_x,3],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":12,"s":[to_x,3]}]},
                "o":{"a":1,"k":[{"t":4,"s":[from_opacity],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":12,"s":[to_opacity]}]}}
        ]})
    };
    let mut source = fixture();
    source["ip"] = json!(4);
    source["op"] = json!(20);
    source["fr"] = json!(10);
    let layer = &mut source["layers"][0];
    layer["ip"] = json!(4);
    layer["op"] = json!(20);
    layer["ks"]["p"]["k"] = json!([2, 1, 0]);
    layer["shapes"] = json!([
        group([0, 1, 0, 1], 33, 21, 100, 25),
        group([1, 0, 0, 1], 5, 21, 50, 100)
    ]);

    let art = parse(&source).unwrap();
    assert!(art.uses_sibling_group_animation());
    let layer = &art.layers[0];
    assert_eq!(
        layer
            .transform_groups
            .iter()
            .map(|g| (g.first_shape, g.end_shape))
            .collect::<Vec<_>>(),
        [(0, 1), (1, 2)]
    );
    assert_eq!(
        layer
            .opacity_groups
            .iter()
            .map(|g| (g.first_shape, g.end_shape))
            .collect::<Vec<_>>(),
        [(0, 1), (1, 2)]
    );
    assert_eq!(art.frame_at(Time::ZERO), Some(4));
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(400),
        ClipSource::Lottie(Arc::new(art.clone())),
        Time::from_millis(200),
        Some(art.duration()),
    );
    clip.speed = Speed::from_factor(2.0);
    for (ms, authored) in [(100, 8), (300, 12)] {
        assert_eq!(
            art.frame_at(clip.source_time(Time::from_millis(ms))),
            Some(authored)
        );
    }

    let sample = |art: &ct_model::lottie::LottieArtwork, frame| {
        assert!(lottie_group_motion_sample_valid(art, frame));
        rasterize_lottie(art, frame, [64, 48]).unwrap()
    };
    let check = |raster: &crate::Raster, x, expected: [u8; 4]| {
        let actual = raster.pixel(x, 7);
        assert!(
            actual
                .into_iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 1),
            "{x},7: {actual:?}, expected {expected:?}"
        );
    };
    let start = sample(&art, 4);
    check(&start, 10, [128, 0, 0, 128]);
    check(&start, 38, [0, 255, 0, 255]);
    check(&start, 26, [0; 4]);
    let middle = sample(&art, 8);
    check(&middle, 18, [191, 0, 0, 191]);
    check(&middle, 32, [0, 159, 0, 159]);
    check(&middle, 10, [0; 4]);
    let end = sample(&art, 12);
    check(&end, 26, [191, 64, 0, 255]);
    check(&end, 18, [0; 4]);

    // The front sibling has a valid base shape and an invalid sampled product.
    // Only this range can skip the bad product when its own opacity is zero.
    let mut invalid = art;
    let layer = &mut invalid.layers[0];
    layer.shapes[1].transform[0] = 1_000_000.0;
    let terminal = |frame, value| LottieKey {
        frame,
        value,
        easing: LottieEase::Hold,
    };
    layer.transform_groups[1].transform.scale = LottieTrack::Keyframes(vec![
        terminal(4.0, [100.0, 100.0]),
        terminal(8.0, [100.1, 100.0]),
    ]);
    invalid.validate().unwrap();
    assert!(!lottie_group_motion_sample_valid(&invalid, 8));
    assert!(rasterize_lottie(&invalid, 8, [64, 48]).is_none());
    let layer = &mut invalid.layers[0];
    layer.opacity_groups[1].opacity_track = Some(LottieTrack::Keyframes(vec![
        LottieKey {
            frame: 4.0,
            value: 100.0,
            easing: LottieEase::Hold,
        },
        LottieKey {
            frame: 8.0,
            value: 0.0,
            easing: LottieEase::Hold,
        },
    ]));
    let zero = sample(&invalid, 8);
    check(&zero, 18, [191, 0, 0, 191]);
    check(&zero, 32, [0; 4]);
}
