use super::*;
use crate::svg::{SvgCommand, SvgFill, SvgPaint};
use crate::{Group, Project};
use std::sync::Arc;

fn artwork() -> LottieArtwork {
    let shape = SvgShape {
        path: vec![
            SvgCommand::Move([0.0, 0.0]),
            SvgCommand::Line([8.0, 0.0]),
            SvgCommand::Line([8.0, 8.0]),
            SvgCommand::Close,
        ],
        transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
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
        name: "Static group persistence".into(),
        viewport: [16, 8],
        frame_rate: FrameRate::FPS_30,
        in_frame: 0,
        out_frame: 60,
        layers: vec![LottieLayer {
            in_frame: 0.0,
            out_frame: 60.0,
            transform: Default::default(),
            opacity: opaque_layer(),
            shapes: vec![shape.clone(), shape.clone(), shape],
            paint_tracks: Vec::new(),
            paint_opacity_tracks: Vec::new(),
            opacity_groups: Vec::new(),
            transform_groups: Vec::new(),
        }],
    }
}
fn project(artwork: LottieArtwork) -> Project {
    let mut project = Project::default();
    let duration = artwork.duration();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                duration,
                ClipSource::Lottie(Arc::new(artwork)),
                Time::ZERO,
                Some(duration),
            ),
        )
        .unwrap();
    project
}
fn range(first_shape: usize, end_shape: usize, opacity: f64) -> LottieOpacityGroup {
    LottieOpacityGroup {
        first_shape,
        end_shape,
        opacity,
        opacity_track: None,
    }
}

#[test]
fn omitted_groups_preserve_legacy_versions_and_only_new_ranges_use_format28() {
    let mut art = artwork();
    let old = serde_json::to_value(&art).unwrap();
    assert!(old["layers"][0].get("opacity_groups").is_none());
    let loaded: LottieArtwork = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(loaded, art);
    assert_eq!(serde_json::to_value(&loaded).unwrap(), old);
    assert_eq!(project(loaded).required_version(), 22);
    art.layers[0].opacity = LottieTrack::Static(50.0);
    assert_eq!(project(art.clone()).required_version(), 24);
    art.layers[0].paint_tracks.push(LottiePaintTrack {
        shape: 0,
        stroke: false,
        color: LottieTrack::Keyframes(vec![
            LottieKey {
                frame: 0.0,
                value: [1.0, 0.0, 0.0],
                easing: LottieEase::Hold,
            },
            LottieKey {
                frame: 30.0,
                value: [0.0, 1.0, 0.0],
                easing: LottieEase::Hold,
            },
        ]),
    });
    assert_eq!(project(art.clone()).required_version(), 27);
    art.layers[0].opacity_groups = vec![range(0, 2, 50.0), range(2, 3, 0.0)];
    let p = project(art);
    assert_eq!(p.required_version(), 28);
    let json = p.to_json(None).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&json).unwrap()["version"],
        28
    );
    assert_eq!(Project::from_json(&json, None).unwrap(), p);
    assert_eq!(
        Project::from_json(&json, None)
            .unwrap()
            .to_json(None)
            .unwrap(),
        json
    );
    let mut nested = Project::default();
    nested
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Group(Box::new(Group::new(p.timeline))),
                Time::ZERO,
                Some(Time::from_seconds(2.0)),
            ),
        )
        .unwrap();
    assert_eq!(nested.required_version(), 28);
    assert_eq!(
        Project::from_json(&nested.to_json(None).unwrap(), None).unwrap(),
        nested
    );
}

#[test]
fn corrupt_empty_overlapping_nested_unordered_outside_and_nonfinite_ranges_refuse() {
    for groups in [
        vec![range(0, 0, 50.0)],
        vec![range(0, 4, 50.0)],
        vec![range(2, 1, 50.0)],
        vec![range(0, 2, 50.0), range(1, 3, 50.0)],
        vec![range(0, 3, 50.0), range(1, 2, 50.0)],
        vec![range(2, 3, 50.0), range(0, 1, 50.0)],
        vec![range(0, 1, -0.1)],
        vec![range(0, 1, 100.1)],
        vec![range(0, 1, f64::NAN)],
        vec![range(0, 1, f64::INFINITY)],
    ] {
        let mut art = artwork();
        art.layers[0].opacity_groups = groups;
        assert!(art.validate().is_err());
        assert!(project(art).to_json(None).is_err());
    }
    let mut art = artwork();
    art.layers[0].opacity_groups = vec![range(0, 1, 100.0), range(1, 3, 0.0)];
    art.validate().unwrap();
    let json = project(art).to_json(None).unwrap();
    let mut data: serde_json::Value = serde_json::from_str(&json).unwrap();
    data["timeline"]["tracks"][0]["clips"][0]["source"]["Lottie"]["layers"][0]["opacity_groups"]
        [0]["end_shape"] = serde_json::json!(4);
    assert!(Project::from_json(&data.to_string(), None).is_err());
}

fn animated_opacity(from: f64, to: f64) -> LottieTrack<f64> {
    LottieTrack::Keyframes(vec![
        LottieKey {
            frame: 0.0,
            value: from,
            easing: LottieEase::Linear,
        },
        LottieKey {
            frame: 30.0,
            value: to,
            easing: LottieEase::Hold,
        },
    ])
}

#[test]
fn animated_group_opacity34_preserves_static_bytes_samples_and_nested_roundtrip() {
    let mut art = artwork();
    art.layers[0].opacity_groups = vec![range(0, 2, 50.0), range(2, 3, 25.0)];
    let json = serde_json::to_value(&art).unwrap();
    assert!(
        json["layers"][0]["opacity_groups"][0]
            .get("opacity_track")
            .is_none()
    );
    let loaded: LottieArtwork = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(serde_json::to_value(&loaded).unwrap(), json);
    let old = project(loaded).to_json(None).unwrap();
    assert_eq!(
        Project::from_json(&old, None)
            .unwrap()
            .to_json(None)
            .unwrap(),
        old
    );
    assert_eq!(project(art.clone()).required_version(), 28);
    let group = &mut art.layers[0].opacity_groups[0];
    group.opacity = 100.0;
    group.opacity_track = Some(animated_opacity(0.0, 100.0));
    for (frame, expected) in [(-1.0, 0.0), (15.0, 0.5), (30.0, 1.0), (99.0, 1.0)] {
        assert_eq!(group.opacity_at(frame), Some(expected));
    }
    assert!(group.opacity_at(f64::NAN).is_none());
    if let Some(LottieTrack::Keyframes(keys)) = &mut group.opacity_track {
        keys[0].easing = LottieEase::Hold;
    }
    assert_eq!(group.opacity_at(29.0), Some(0.0));
    let inner = project(art);
    assert_eq!(inner.required_version(), 34);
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
    let loaded = Project::from_json(&json, None).unwrap();
    assert_eq!(loaded, outer);
    assert_eq!(loaded.to_json(None).unwrap(), json);
    let mut bad: serde_json::Value = serde_json::from_str(&json).unwrap();
    bad["version"] = 33.into();
    assert!(
        Project::from_json(&bad.to_string(), None)
            .unwrap_err()
            .to_string()
            .contains("requires format 34")
    );
}

#[test]
fn animated_group_opacity34_invalid_base_tracks_combinations_and_shared_keys_refuse() {
    for invalid in 0..8 {
        let mut art = artwork();
        let mut group = range(0, 2, 100.0);
        group.opacity_track = Some(animated_opacity(0.0, 100.0));
        match invalid {
            0 => group.opacity = 50.0,
            1 => group.opacity_track = Some(LottieTrack::Static(50.0)),
            2 => group.opacity_track = Some(animated_opacity(f64::NAN, 100.0)),
            3 => group.opacity_track = Some(animated_opacity(0.0, 100.01)),
            4 => group.end_shape = 0,
            5 => {
                let mut other = range(2, 3, 100.0);
                other.opacity_track = Some(animated_opacity(0.0, 100.0));
                // The exact old refusal becomes a valid disjoint pair.
                let mut pair = art.clone();
                pair.layers[0]
                    .opacity_groups
                    .extend([group.clone(), other.clone()]);
                pair.validate().unwrap();
                assert!(pair.uses_sibling_group_animation());
                let mut middle = group.clone();
                middle.first_shape = 1;
                group.end_shape = 1;
                art.layers[0].opacity_groups.extend([middle, other]);
            }
            6 => art.layers[0].transform_groups.push(LottieTransformGroup {
                first_shape: 1,
                end_shape: 2,
                transform: LottieTransform {
                    rotation: animated_opacity(0.0, 90.0),
                    ..Default::default()
                },
            }),
            _ => {
                if let Some(LottieTrack::Keyframes(keys)) = &mut group.opacity_track {
                    keys[1].frame = 0.0;
                }
            }
        }
        art.layers[0].opacity_groups.insert(0, group);
        assert!(art.validate().is_err(), "case{invalid}");
        assert!(project(art).to_json(None).is_err(), "case{invalid}");
    }
    let mut art = artwork();
    let mut group = range(0, 2, 100.0);
    group.opacity_track = Some(LottieTrack::Keyframes(
        (0..MAX_LOTTIE_KEYS)
            .map(|frame| LottieKey {
                frame: frame as f64,
                value: 50.0,
                easing: LottieEase::Hold,
            })
            .collect(),
    ));
    art.layers[0].opacity_groups.push(group);
    art.validate().unwrap();
    art.layers[0].opacity = animated_opacity(100.0, 50.0);
    assert!(
        art.validate().is_err(),
        "group/layer opacity share4096 keys"
    );
}

#[test]
fn same_group_motion_opacity35_is_used_only_and_roundtrips_nested_without_new_fields() {
    let motion = LottieTransformGroup {
        first_shape: 0,
        end_shape: 2,
        transform: LottieTransform {
            rotation: animated_opacity(0.0, 90.0),
            ..Default::default()
        },
    };
    let mut art = artwork();
    art.layers[0].transform_groups.push(motion.clone());
    art.layers[0].opacity_groups.push(range(0, 2, 50.0));
    art.validate().unwrap();
    assert!(!art.uses_combined_group_animation());
    let static_project = project(art.clone());
    assert_eq!(static_project.required_version(), 33);
    let static_json = static_project.to_json(None).unwrap();
    assert_eq!(
        Project::from_json(&static_json, None)
            .unwrap()
            .to_json(None)
            .unwrap(),
        static_json
    );
    assert!(
        serde_json::to_value(&art).unwrap()["layers"][0]["opacity_groups"][0]
            .get("opacity_track")
            .is_none()
    );
    // Exact former invalid6 model input: same range, base100, opacity0 to100.
    art.layers[0].opacity_groups[0].opacity = 100.0;
    art.layers[0].opacity_groups[0].opacity_track = Some(animated_opacity(0.0, 100.0));
    art.validate().unwrap();
    assert!(art.uses_combined_group_animation());
    let combined = project(art.clone());
    assert_eq!(combined.required_version(), 35);
    let mut outer = Project::default();
    outer
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Group(Box::new(Group::new(combined.timeline))),
                Time::ZERO,
                Some(Time::from_seconds(2.0)),
            ),
        )
        .unwrap();
    let json = outer.to_json(None).unwrap();
    assert_eq!(Project::from_json(&json, None).unwrap(), outer);
    assert_eq!(
        Project::from_json(&json, None)
            .unwrap()
            .to_json(None)
            .unwrap(),
        json
    );
    let mut mislabeled: serde_json::Value = serde_json::from_str(&json).unwrap();
    mislabeled["version"] = 34.into();
    assert!(
        Project::from_json(&mislabeled.to_string(), None)
            .unwrap_err()
            .to_string()
            .contains("requires format 35")
    );
    // Motion33 and opacity34 on separate layers have no combined state.
    let mut separate = art.layers[0].clone();
    separate.transform_groups.clear();
    art.layers[0].opacity_groups.clear();
    art.layers.push(separate);
    art.validate().unwrap();
    assert!(!art.uses_combined_group_animation());
    assert_eq!(project(art).required_version(), 34);
}

#[test]
fn animated_motion_opacity_ranges_must_match_or_be_disjoint_within_shared_key_limit() {
    let mut art = artwork();
    art.layers[0].transform_groups.push(LottieTransformGroup {
        first_shape: 0,
        end_shape: 2,
        transform: LottieTransform {
            rotation: animated_opacity(0.0, 90.0),
            ..Default::default()
        },
    });
    let mut opacity = range(0, 2, 100.0);
    opacity.opacity_track = Some(animated_opacity(0.0, 100.0));
    art.layers[0].opacity_groups.push(opacity);
    // An animated-opacity group completely outside the motion range is a sibling.
    let mut disjoint = art.clone();
    disjoint.layers[0].opacity_groups[0].first_shape = 2;
    disjoint.layers[0].opacity_groups[0].end_shape = 3;
    disjoint.validate().unwrap();
    assert!(disjoint.uses_sibling_group_animation());
    assert!(!disjoint.uses_combined_group_animation());
    for (first, end) in [(0, 1), (1, 2), (0, 3)] {
        let mut invalid = art.clone();
        invalid.layers[0].opacity_groups[0].first_shape = first;
        invalid.layers[0].opacity_groups[0].end_shape = end;
        assert!(invalid.validate().is_err(), "mismatched {first}..{end}");
        assert!(project(invalid).to_json(None).is_err());
    }
    let keys = (0..MAX_LOTTIE_KEYS - 2)
        .map(|frame| LottieKey {
            frame: frame as f64,
            value: 50.0,
            easing: LottieEase::Hold,
        })
        .collect();
    art.layers[0].opacity_groups[0].opacity_track = Some(LottieTrack::Keyframes(keys));
    art.validate().unwrap();
    let Some(LottieTrack::Keyframes(keys)) = &mut art.layers[0].opacity_groups[0].opacity_track
    else {
        panic!()
    };
    keys.push(LottieKey {
        frame: MAX_LOTTIE_KEYS as f64,
        value: 50.0,
        easing: LottieEase::Hold,
    });
    assert!(art.validate().is_err(), "motion and opacity share4096 keys");
}
