use super::*;
use crate::svg::{SvgCommand, SvgFill, SvgPaint};
use crate::{Group, Project};
use std::sync::Arc;

fn art() -> LottieArtwork {
    let shape = SvgShape {
        path: vec![
            SvgCommand::Move([0.0, 0.0]),
            SvgCommand::Line([4.0, 0.0]),
            SvgCommand::Line([4.0, 2.0]),
            SvgCommand::Line([0.0, 2.0]),
            SvgCommand::Close,
        ],
        transform: [1.0, 0.0, 0.0, 1.0, 4.0, 2.0],
        fill: Some(SvgFill {
            paint: SvgPaint {
                gradient: None,
                original: [255, 0, 0, 255],
                override_color: None,
                opacity: 1.0,
            },
            even_odd: false,
        }),
        stroke: None,
    };
    LottieArtwork {
        name: "Direct group motion".into(),
        viewport: [48, 32],
        frame_rate: FrameRate::new(10, 1),
        in_frame: 0,
        out_frame: 20,
        layers: vec![LottieLayer {
            in_frame: 0.0,
            out_frame: 20.0,
            transform: LottieTransform::default(),
            opacity: opaque_layer(),
            shapes: vec![shape.clone(), shape],
            paint_tracks: vec![],
            paint_opacity_tracks: vec![],
            opacity_groups: vec![],
            transform_groups: vec![],
        }],
    }
}
fn keys<T>(first: T, last: T) -> LottieTrack<T> {
    LottieTrack::Keyframes(vec![
        LottieKey {
            frame: 0.0,
            value: first,
            easing: LottieEase::Linear,
        },
        LottieKey {
            frame: 10.0,
            value: last,
            easing: LottieEase::Hold,
        },
    ])
}
fn motion() -> LottieTransformGroup {
    LottieTransformGroup {
        first_shape: 1,
        end_shape: 2,
        transform: LottieTransform {
            anchor: [1.0, 1.0],
            position: keys([18.0, 4.0], [20.0, 5.0]),
            scale: keys([100.0, 100.0], [200.0, 100.0]),
            rotation: keys(0.0, 90.0),
        },
    }
}
fn project(art: LottieArtwork) -> Project {
    let duration = art.duration();
    let mut p = Project::default();
    p.timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                duration,
                ClipSource::Lottie(Arc::new(art)),
                Time::ZERO,
                Some(duration),
            ),
        )
        .unwrap();
    p
}

#[test]
fn unused_group_motion_omits_bytes_and_used_nested_ranges_require33() {
    let mut art = art();
    let json = serde_json::to_value(&art).unwrap();
    assert!(json["layers"][0].get("transform_groups").is_none());
    let loaded: LottieArtwork = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(serde_json::to_value(&loaded).unwrap(), json);
    assert_eq!(project(loaded).required_version(), 22);
    art.layers[0]
        .paint_opacity_tracks
        .push(LottiePaintOpacityTrack {
            shape: 1,
            stroke: false,
            opacity: keys(0.0, 100.0),
        });
    let opacity = project(art.clone());
    let old = opacity.to_json(None).unwrap();
    assert_eq!(opacity.required_version(), 32);
    assert_eq!(
        Project::from_json(&old, None)
            .unwrap()
            .to_json(None)
            .unwrap(),
        old
    );
    art.layers[0].transform_groups.push(motion());
    let inner = project(art);
    assert_eq!(inner.required_version(), 33);
    let mut outer = Project::default();
    outer
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Group(Box::new(Group::new(inner.timeline))),
                Time::ZERO,
                Some(Time::from_seconds(2.0)),
            ),
        )
        .unwrap();
    let json = outer.to_json(None).unwrap();
    let reopened = Project::from_json(&json, None).unwrap();
    assert_eq!(reopened, outer);
    assert_eq!(reopened.to_json(None).unwrap(), json);
    let mut bad: serde_json::Value = serde_json::from_str(&json).unwrap();
    bad["version"] = 32.into();
    assert!(
        Project::from_json(&bad.to_string(), None)
            .unwrap_err()
            .to_string()
            .contains("requires format 33")
    );
}

#[test]
fn authored_group_tracks_reuse_clockwise_anchor_scale_order_and_hold() {
    let mut art = art();
    art.layers[0].transform_groups.push(motion());
    art.validate().unwrap();
    let group = &art.layers[0].transform_groups[0];
    for (frame, expected) in [
        (0.0, [1.0, 0.0, 0.0, 1.0, 17.0, 3.0]),
        (10.0, [0.0, 2.0, -1.0, 0.0, 21.0, 3.0]),
        (99.0, [0.0, 2.0, -1.0, 0.0, 21.0, 3.0]),
    ] {
        let actual = group.transform.matrix_at(frame).unwrap();
        assert!(
            actual
                .into_iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() < 1e-9),
            "frame{frame}: {actual:?}"
        );
    }
    if let LottieTrack::Keyframes(keys) = &mut art.layers[0].transform_groups[0].transform.rotation
    {
        keys[0].easing = LottieEase::Hold;
    }
    let actual = art.layers[0].transform_groups[0]
        .transform
        .matrix_at(5.0)
        .unwrap();
    assert_eq!(actual, [1.5, 0.0, 0.0, 1.0, 17.5, 3.5]);
}

#[test]
fn invalid_duplicate_ranges_static_tracks_crossing_groups_and_global_keys_refuse() {
    for invalid in 0..8 {
        let mut art = art();
        let mut group = motion();
        match invalid {
            0 => group.first_shape = 2,
            1 => group.end_shape = 3,
            2 => group.transform = LottieTransform::default(),
            3 => group.transform.anchor[0] = f64::NAN,
            4 => group.transform.scale = LottieTrack::Static([1600.1, 100.0]),
            5 => art.layers[0].transform_groups.push(group.clone()),
            6 => art.layers[0].opacity_groups.push(LottieOpacityGroup {
                first_shape: 0,
                end_shape: 2,
                opacity: 50.0,
                opacity_track: None,
            }),
            _ => {
                if let LottieTrack::Keyframes(keys) = &mut group.transform.rotation {
                    keys[1].frame = 0.0;
                }
            }
        }
        art.layers[0].transform_groups.push(group);
        assert!(art.validate().is_err(), "case{invalid}");
        assert!(project(art).to_json(None).is_err(), "case{invalid}");
    }
    let mut art = art();
    let mut group = motion();
    group.transform.scale = LottieTrack::Static([100.0, 100.0]);
    group.transform.rotation = LottieTrack::Static(0.0);
    group.transform.position = LottieTrack::Keyframes(
        (0..MAX_LOTTIE_KEYS)
            .map(|frame| LottieKey {
                frame: frame as f64,
                value: [0.0, 0.0],
                easing: LottieEase::Hold,
            })
            .collect(),
    );
    art.layers[0].transform_groups.push(group);
    art.validate().unwrap();
    art.layers[0]
        .paint_opacity_tracks
        .push(LottiePaintOpacityTrack {
            shape: 1,
            stroke: false,
            opacity: keys(0.0, 100.0),
        });
    assert!(
        art.validate().is_err(),
        "group and paint tracks share the4096-key budget"
    );
}

#[test]
fn lottie_sibling_groups_use_format45_only_for_two_ranges_in_one_layer() {
    let mut art = art();
    let mut sibling = motion();
    sibling.first_shape = 0;
    sibling.end_shape = 1;
    art.layers[0].transform_groups.push(sibling.clone());
    let one = project(art.clone());
    assert_eq!(one.required_version(), 33);
    assert!(!art.uses_sibling_group_animation());
    art.layers[0].transform_groups.push(motion());
    art.validate().unwrap();
    assert!(art.uses_sibling_group_animation());

    let mut reordered = art.clone();
    reordered.layers[0].transform_groups.swap(0, 1);
    assert!(reordered.validate().is_err());

    let mut duplicate = art.clone();
    duplicate.layers[0].transform_groups[1].first_shape = 0;
    assert!(duplicate.validate().is_err());

    let mut separate_layers = art.clone();
    let mut layer = separate_layers.layers[0].clone();
    separate_layers.layers[0].transform_groups.remove(1);
    layer.transform_groups.remove(0);
    separate_layers.layers.push(layer);
    separate_layers.validate().unwrap();
    assert!(!separate_layers.uses_sibling_group_animation());
    assert_eq!(project(separate_layers).required_version(), 33);

    let inside = project(art);
    let mut outside = Project::default();
    let duration = inside.timeline.end();
    outside
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                duration,
                ClipSource::Group(Box::new(Group::new(inside.timeline))),
                Time::ZERO,
                Some(duration),
            ),
        )
        .unwrap();
    assert_eq!(outside.required_version(), 45);
    let json = outside.to_json(None).unwrap();
    let reopened = Project::from_json(&json, None).unwrap();
    assert_eq!(reopened, outside);
    assert_eq!(reopened.to_json(None).unwrap(), json);
    let mut wrong: serde_json::Value = serde_json::from_str(&json).unwrap();
    wrong["version"] = 44.into();
    assert!(
        Project::from_json(&wrong.to_string(), None)
            .unwrap_err()
            .to_string()
            .contains("animated sibling Lottie groups require format 45")
    );
}
