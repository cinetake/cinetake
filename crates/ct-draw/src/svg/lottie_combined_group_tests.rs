use super::*;
use ct_model::lottie::{LottieEase, LottieKey, LottiePaintOpacityTrack, LottieTrack};
use ct_model::{Clip, ClipSource, Speed, Time};
use serde_json::json;
use std::sync::Arc;

#[test]
fn combined_group35_moves_once_composited_alpha_and_sampled_zero_skips_only_hidden_range() {
    let leaf = |x, color| json!({"ty":"gr","it":[{"ty":"rc","p":{"a":0,"k":[2,1]},"s":{"a":0,"k":[4,2]},"r":{"a":0,"k":0}},{"ty":"fl","c":color,"o":{"a":0,"k":100}},{"ty":"tr","p":{"a":0,"k":[x,2]},"s":{"a":0,"k":[300,600]}}]});
    let blue = json!({"a":1,"k":[{"t":0,"s":[0,0,1],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[0,1,0]}]});
    let source = json!({"v":"5.12.2","w":40,"h":20,"ip":0,"op":20,"fr":10,"layers":[{"ty":4,"ip":0,"op":20,"ks":{"o":{"a":0,"k":50}},"shapes":[
        {"ty":"gr","it":[leaf(12,blue),leaf(5,json!({"a":0,"k":[1,0,0,1]})),{"ty":"tr","p":{"a":1,"k":[{"t":0,"s":[0,0],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[8,0]}]},"o":{"a":1,"k":[{"t":0,"s":[100],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[50]}]}}]},
        {"ty":"gr","it":[{"ty":"rc","p":{"a":0,"k":[37,2]},"s":{"a":0,"k":[4,4]},"r":{"a":0,"k":0}},{"ty":"fl","c":{"a":0,"k":[0,1,0,1]}},{"ty":"tr","o":{"a":0,"k":25}}]}
    ]}]});
    let mut art =
        crate::lottie_import::parse_lottie("Combined group", &serde_json::to_vec(&source).unwrap())
            .unwrap();
    let layer = &art.layers[0];
    assert_eq!(
        (
            layer.transform_groups[0].first_shape,
            layer.transform_groups[0].end_shape
        ),
        (1, 3)
    );
    assert_eq!(
        (
            layer.opacity_groups[1].first_shape,
            layer.opacity_groups[1].end_shape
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
    for (frame, x, red, front) in [
        (0, 6, [128, 0, 0, 128], [0, 0, 128, 128]),
        (5, 10, [96, 0, 0, 96], [0, 48, 48, 96]),
        (10, 14, [64, 0, 0, 64], [0, 64, 0, 64]),
    ] {
        assert!(lottie_group_motion_sample_valid(&art, frame));
        let raster = rasterize_lottie(&art, frame, [40, 20]).unwrap();
        pixel(&raster, x, 8, red);
        pixel(&raster, x + 8, 8, front);
        pixel(&raster, x + 16, 8, front);
        pixel(&raster, 37, 2, [0, 32, 0, 32]);
        assert_eq!(
            raster.pixel(x + 8, 8)[0],
            0,
            "group overlap hides red before alpha"
        );
    }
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
    let groups = art.layers[0].opacity_groups.clone();
    let motions = art.layers[0].transform_groups.clone();
    art.layers[0].shapes[2]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = Some([200, 0, 255, 255]);
    pixel(
        &rasterize_lottie(&art, 5, [40, 20]).unwrap(),
        18,
        8,
        [75, 0, 96, 96],
    );
    art.layers[0].shapes[2]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = None;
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
    let raster = rasterize_lottie(&art, 5, [40, 20]).unwrap();
    pixel(&raster, 18, 8, [24, 36, 36, 96]);
    pixel(&raster, 26, 8, [0, 36, 36, 72]);
    assert_eq!(art.layers[0].opacity_groups, groups);
    assert_eq!(art.layers[0].transform_groups, motions);
    art.layers[0].paint_opacity_tracks.clear();
    // A valid model can have a later unrepresentable group/local product.
    // Both guard and raster must skip exactly the sampled-zero group, not its sibling.
    art.layers[0].shapes[1].transform = [1_000_000.0, 0.0, 0.0, 1.0, 0.0, 8.0];
    let transform = &mut art.layers[0].transform_groups[0].transform;
    transform.position = LottieTrack::Static([0.0, 0.0]);
    transform.scale = LottieTrack::Keyframes(vec![
        LottieKey {
            frame: 0.0,
            value: [100.0, 100.0],
            easing: LottieEase::Hold,
        },
        LottieKey {
            frame: 5.0,
            value: [100.0001, 100.0],
            easing: LottieEase::Hold,
        },
        LottieKey {
            frame: 15.0,
            value: [100.0, 100.0],
            easing: LottieEase::Hold,
        },
    ]);
    art.layers[0].opacity_groups[1].opacity_track = Some(LottieTrack::Keyframes(vec![
        LottieKey {
            frame: 0.0,
            value: 100.0,
            easing: LottieEase::Hold,
        },
        LottieKey {
            frame: 10.0,
            value: 0.0,
            easing: LottieEase::Hold,
        },
        LottieKey {
            frame: 15.0,
            value: 100.0,
            easing: LottieEase::Hold,
        },
    ]));
    art.validate().unwrap();
    for frame in [4, 15] {
        assert!(lottie_group_motion_sample_valid(&art, frame));
        pixel(
            &rasterize_lottie(&art, frame, [40, 20]).unwrap(),
            6,
            9,
            [128, 0, 0, 128],
        );
    }
    assert!(!lottie_group_motion_sample_valid(&art, 5));
    assert!(rasterize_lottie(&art, 5, [40, 20]).is_none());
    assert!(lottie_group_motion_sample_valid(&art, 10));
    let zero = rasterize_lottie(&art, 10, [40, 20]).unwrap();
    pixel(&zero, 6, 9, [0; 4]);
    pixel(&zero, 37, 2, [0, 32, 0, 32]);
}
