use super::*;
use ct_model::lottie::{
    LottieEase, LottieKey, LottiePaintOpacityTrack, LottiePaintTrack, LottieTrack,
};
use ct_model::{Clip, ClipSource, Speed, Time};
use serde_json::json;
use std::sync::Arc;

fn artwork() -> LottieArtwork {
    let rectangle = |position, size, color| {
        json!({"ty":"gr","it":[
            {"ty":"rc","p":{"a":0,"k":position},"s":{"a":0,"k":size},"r":{"a":0,"k":0}},
            {"ty":"fl","c":{"a":0,"k":color},"o":{"a":0,"k":100}}
        ]})
    };
    let mut local = rectangle([2, 1], [4, 2], [1, 0, 0, 1]);
    local["it"]
        .as_array_mut()
        .unwrap()
        .push(json!({"ty":"tr","p":{"a":0,"k":[4,2]}}));
    let source = json!({"v":"5.12.2","w":48,"h":32,"ip":0,"op":20,"fr":10,"layers":[{
        "ty":4,"ip":0,"op":20,"ks":{"p":{"a":0,"k":[3,4]}},"shapes":[
            {"ty":"gr","it":[local,{"ty":"tr","a":{"a":0,"k":[1,1]},"p":{"a":1,"k":[{"t":0,"s":[18,4],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[20,5]}]},"s":{"a":1,"k":[{"t":0,"s":[100,100],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[200,100]}]},"r":{"a":1,"k":[{"t":0,"s":[0],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":10,"s":[90]}]},"o":{"a":0,"k":100}}]},
            rectangle([4,3],[4,2],[0,1,0,1])
        ]
    }]});
    crate::lottie_import::parse_lottie(
        "Noncommuting group matrices",
        &serde_json::to_vec(&source).unwrap(),
    )
    .unwrap()
}
fn pixel(raster: &Raster, x: u32, y: u32, expected: [u8; 4]) {
    assert_eq!(raster.pixel(x, y), expected, "literal pixel{x},{y}");
}

#[test]
fn layer_group_rotation_scale_and_descendant_translation_do_not_commute_or_move_siblings() {
    let art = artwork();
    assert_eq!(
        (
            art.layers[0].transform_groups[0].first_shape,
            art.layers[0].transform_groups[0].end_shape
        ),
        (1, 2)
    );
    for (frame, x, y) in [(0, 25, 10), (5, 25, 14), (10, 21, 17)] {
        let raster = rasterize_lottie(&art, frame, [48, 32]).unwrap();
        pixel(&raster, x, y, [255, 0, 0, 255]);
        pixel(&raster, 7, 7, [0, 255, 0, 255]);
        pixel(&raster, 21, 7, [0; 4]);
        if frame > 0 {
            pixel(&raster, 25, 10, [0; 4]);
        }
    }
    // At frame10 the asymmetric local rectangle maps to x20..22,y15..23:
    // layerT(3,4) * groupT(20,5) R90 S(2,1) T(-1,-1) * localT(4,2).
    let raster = rasterize_lottie(&art, 10, [48, 32]).unwrap();
    pixel(&raster, 20, 22, [255, 0, 0, 255]);
    pixel(&raster, 22, 22, [0; 4]);
    pixel(&raster, 20, 23, [0; 4]);
    let mut invalid = art;
    invalid.layers[0].transform_groups[0].transform.rotation = LottieTrack::Static(f64::NAN);
    assert!(rasterize_lottie(&invalid, 10, [48, 32]).is_none());

    // Model-valid key values can still exceed the established local SVG bounds
    // after composition. The exact boundary draws; the next sampled bound
    // refuses the entire raster instead of returning a partial/black success.
    for coefficient in [true, false] {
        let mut boundary = artwork();
        let layer = &mut boundary.layers[0];
        layer.shapes[1].path = vec![
            SvgCommand::Move([0.0, 0.0]),
            SvgCommand::Line([if coefficient { 1.0 } else { 1_000_000.0 }, 0.0]),
            SvgCommand::Line([if coefficient { 1.0 } else { 1_000_000.0 }, 1.0]),
            SvgCommand::Close,
        ];
        layer.shapes[1].transform = [
            if coefficient { 1_000_000.0 } else { 1.0 },
            0.0,
            0.0,
            1.0,
            0.0,
            0.0,
        ];
        let transform = &mut layer.transform_groups[0].transform;
        transform.anchor = [0.0, 0.0];
        transform.position = LottieTrack::Static([0.0, 0.0]);
        transform.rotation = LottieTrack::Static(0.0);
        let (first, last) = if coefficient {
            (100.0, 100.0001)
        } else {
            (1000.0, 1000.001)
        };
        transform.scale = LottieTrack::Keyframes(vec![
            LottieKey {
                frame: 0.0,
                value: [first, 100.0],
                easing: LottieEase::Linear,
            },
            LottieKey {
                frame: 10.0,
                value: [last, 100.0],
                easing: LottieEase::Hold,
            },
        ]);
        boundary.validate().unwrap();
        assert!(
            rasterize_lottie(&boundary, 0, [48, 32]).is_some(),
            "exact boundary"
        );
        assert!(
            rasterize_lottie(&boundary, 10, [48, 32]).is_none(),
            "outside boundary"
        );
    }
}

#[test]
fn moving_range_preserves_rgb_opacity_group_layer_and_trimmed_double_speed_frames() {
    let mut art = artwork();
    let layer = &mut art.layers[0];
    layer.opacity = LottieTrack::Static(50.0);
    layer
        .opacity_groups
        .push(ct_model::lottie::LottieOpacityGroup {
            first_shape: 1,
            end_shape: 2,
            opacity: 50.0,
            opacity_track: None,
        });
    layer.paint_tracks.push(LottiePaintTrack {
        shape: 1,
        stroke: false,
        color: LottieTrack::Keyframes(vec![
            LottieKey {
                frame: 0.0,
                value: [1.0, 0.0, 0.0],
                easing: LottieEase::Linear,
            },
            LottieKey {
                frame: 10.0,
                value: [0.0, 0.0, 1.0],
                easing: LottieEase::Hold,
            },
        ]),
    });
    layer.paint_opacity_tracks.push(LottiePaintOpacityTrack {
        shape: 1,
        stroke: false,
        opacity: LottieTrack::Keyframes(vec![
            LottieKey {
                frame: 0.0,
                value: 0.0,
                easing: LottieEase::Linear,
            },
            LottieKey {
                frame: 10.0,
                value: 100.0,
                easing: LottieEase::Hold,
            },
        ]),
    });
    let authored = layer.transform_groups.clone();
    let mut clip = Clip::new(
        Time::from_millis(1000),
        Time::from_millis(600),
        ClipSource::Lottie(Arc::new(art.clone())),
        Time::from_millis(400),
        Some(Time::from_seconds(2.0)),
    );
    clip.speed = Speed::from_factor(2.0);
    assert_eq!(
        art.frame_at(clip.source_time(Time::from_millis(1050) - Time(1))),
        Some(4)
    );
    for (time, frame, x, y, expected) in [
        (1050, 5, 25, 14, [16, 0, 16, 32]),
        (1300, 10, 21, 17, [0, 0, 64, 64]),
    ] {
        assert_eq!(
            art.frame_at(clip.source_time(Time::from_millis(time))),
            Some(frame)
        );
        let raster = rasterize_lottie(&art, frame, [48, 32]).unwrap();
        let actual = raster.pixel(x, y);
        assert!(
            actual
                .into_iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 1),
            "{actual:?} expected{expected:?}"
        );
        let actual = raster.pixel(7, 7);
        assert!(
            actual
                .into_iter()
                .zip([0, 128, 0, 128])
                .all(|(a, b)| a.abs_diff(b) <= 1)
        );
    }
    art.layers[0].shapes[1]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = Some([200, 20, 0, 128]);
    let actual = rasterize_lottie(&art, 5, [48, 32]).unwrap().pixel(25, 14);
    assert!(
        actual
            .into_iter()
            .zip([13, 1, 0, 16])
            .all(|(a, b)| a.abs_diff(b) <= 1),
        "override{actual:?}"
    );
    art.layers[0].shapes[1]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = None;
    assert_eq!(art.layers[0].transform_groups, authored);
}
