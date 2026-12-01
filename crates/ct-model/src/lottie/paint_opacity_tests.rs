use super::*;
use crate::svg::{SvgCommand, SvgFill, SvgPaint};
use crate::{Group, Project};
use std::sync::Arc;

fn artwork() -> LottieArtwork {
    LottieArtwork {
        name: "Paint opacity fixture".into(),
        viewport: [16, 8],
        frame_rate: FrameRate::FPS_30,
        in_frame: 0,
        out_frame: 60,
        layers: vec![LottieLayer {
            in_frame: 0.0,
            out_frame: 60.0,
            transform: LottieTransform::default(),
            opacity: opaque_layer(),
            paint_tracks: vec![],
            paint_opacity_tracks: vec![],
            opacity_groups: vec![],
            transform_groups: vec![],
            shapes: vec![SvgShape {
                path: vec![
                    SvgCommand::Move([0.0, 0.0]),
                    SvgCommand::Line([16.0, 0.0]),
                    SvgCommand::Line([16.0, 8.0]),
                    SvgCommand::Close,
                ],
                transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                fill: Some(SvgFill {
                    paint: SvgPaint {
                        gradient: None,
                        original: [255, 0, 0, 128],
                        override_color: None,
                        opacity: 1.0,
                    },
                    even_odd: false,
                }),
                stroke: None,
            }],
        }],
    }
}
fn opacity() -> LottiePaintOpacityTrack {
    LottiePaintOpacityTrack {
        shape: 0,
        stroke: false,
        opacity: LottieTrack::Keyframes(vec![
            LottieKey {
                frame: 0.0,
                value: 0.0,
                easing: LottieEase::Linear,
            },
            LottieKey {
                frame: 30.0,
                value: 100.0,
                easing: LottieEase::Hold,
            },
        ]),
    }
}
fn project(art: LottieArtwork) -> Project {
    let duration = art.duration();
    let mut project = Project::default();
    project
        .timeline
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
    project
}

#[test]
fn unused_opacity_bytes_stay_legacy_and_only_used_nested_tracks_require32() {
    let art = artwork();
    let legacy = serde_json::to_value(&art).unwrap();
    assert!(legacy["layers"][0].get("paint_opacity_tracks").is_none());
    let loaded: LottieArtwork = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(serde_json::to_value(&loaded).unwrap(), legacy);
    assert_eq!(project(loaded).required_version(), 22);
    let mut art = art;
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
    let rgb = project(art.clone());
    assert_eq!(rgb.required_version(), 27);
    let rgb_json = rgb.to_json(None).unwrap();
    let rgb_loaded = Project::from_json(&rgb_json, None).unwrap();
    assert_eq!(rgb_loaded.to_json(None).unwrap(), rgb_json);
    art.layers[0].paint_opacity_tracks.push(opacity());
    let inner = project(art);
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
    assert_eq!(outer.required_version(), 32);
    let json = outer.to_json(None).unwrap();
    let loaded = Project::from_json(&json, None).unwrap();
    assert_eq!(loaded, outer);
    assert_eq!(loaded.to_json(None).unwrap(), json);
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value["version"] = 31.into();
    assert!(
        Project::from_json(&value.to_string(), None)
            .unwrap_err()
            .to_string()
            .contains("requires format 32")
    );
}

#[test]
fn paint_opacity_samples_independently_of_authored_or_override_rgba_and_reset() {
    let mut art = artwork();
    art.layers[0].paint_opacity_tracks.push(opacity());
    art.validate().unwrap();
    for (frame, expected) in [(-5.0, 0.0), (15.0, 0.5), (30.0, 1.0), (99.0, 1.0)] {
        let paint = art.layers[0].paint_at(0, false, frame).unwrap();
        assert_eq!(paint.opacity, expected);
        assert_eq!(paint.color(), [255, 0, 0, 128]);
    }
    let tracks = art.layers[0].paint_opacity_tracks.clone();
    art.layers[0].shapes[0]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = Some([7, 8, 9, 64]);
    let paint = art.layers[0].paint_at(0, false, 15.0).unwrap();
    assert_eq!(paint.opacity, 0.5);
    assert_eq!(paint.color(), [7, 8, 9, 64]);
    art.layers[0].shapes[0]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = None;
    assert_eq!(
        art.layers[0].paint_at(0, false, 15.0).unwrap().color(),
        [255, 0, 0, 128]
    );
    assert_eq!(art.layers[0].paint_opacity_tracks, tracks);
    assert!(art.layers[0].paint_at(0, false, f64::NAN).is_none());
    if let LottieTrack::Keyframes(keys) = &mut art.layers[0].paint_opacity_tracks[0].opacity {
        keys[0].easing = LottieEase::Hold;
    }
    assert_eq!(art.layers[0].paint_at(0, false, 29.0).unwrap().opacity, 0.0);
    assert_eq!(art.layers[0].paint_at(0, false, 30.0).unwrap().opacity, 1.0);
}

#[test]
fn invalid_opacity_slots_values_bases_and_shared_key_budget_refuse() {
    for invalid in 0..9 {
        let mut art = artwork();
        let mut track = opacity();
        match invalid {
            0 => track.shape = 1,
            1 => track.stroke = true,
            2 => track.opacity = LottieTrack::Static(50.0),
            3 => {
                if let LottieTrack::Keyframes(keys) = &mut track.opacity {
                    keys[0].value = f64::NAN;
                }
            }
            4 => {
                if let LottieTrack::Keyframes(keys) = &mut track.opacity {
                    keys[0].value = -0.1;
                }
            }
            5 => {
                if let LottieTrack::Keyframes(keys) = &mut track.opacity {
                    keys[1].value = 100.1;
                }
            }
            6 => {
                if let LottieTrack::Keyframes(keys) = &mut track.opacity {
                    keys[1].frame = 0.0;
                }
            }
            7 => art.layers[0].shapes[0].fill.as_mut().unwrap().paint.opacity = 0.5,
            _ => art.layers[0].paint_opacity_tracks.push(track.clone()),
        }
        art.layers[0].paint_opacity_tracks.push(track);
        assert!(art.validate().is_err(), "case {invalid}");
        assert!(project(art).to_json(None).is_err(), "case {invalid}");
    }
    let mut art = artwork();
    let mut track = opacity();
    track.opacity = LottieTrack::Keyframes(
        (0..MAX_LOTTIE_KEYS)
            .map(|frame| LottieKey {
                frame: frame as f64,
                value: 50.0,
                easing: LottieEase::Hold,
            })
            .collect(),
    );
    art.layers[0].paint_opacity_tracks.push(track);
    art.validate().unwrap();
    art.layers[0].opacity = LottieTrack::Keyframes(vec![LottieKey {
        frame: 0.0,
        value: 100.0,
        easing: LottieEase::Hold,
    }]);
    assert!(
        art.validate().is_err(),
        "paint and layer opacity share the global key budget"
    );
    let mut art = artwork();
    art.layers[0].paint_opacity_tracks.push(opacity());
    let mut value: serde_json::Value =
        serde_json::from_str(&project(art).to_json(None).unwrap()).unwrap();
    value["timeline"]["tracks"][0]["clips"][0]["source"]["Lottie"]["layers"][0]["paint_opacity_tracks"]
        [0]["opacity"]["Keyframes"][0]["value"] = 101.into();
    assert!(Project::from_json(&value.to_string(), None).is_err());
}
