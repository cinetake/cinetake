use super::*;
use crate::Project;
use crate::svg::{SvgCommand, SvgFill, SvgPaint};
use std::sync::Arc;

fn artwork() -> LottieArtwork {
    LottieArtwork {
        name: "Authored paint fixture".into(),
        viewport: [16, 8],
        frame_rate: FrameRate::FPS_30,
        in_frame: 0,
        out_frame: 60,
        layers: vec![LottieLayer {
            in_frame: 0.0,
            out_frame: 60.0,
            transform: LottieTransform::default(),
            opacity: opaque_layer(),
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
                        original: [255, 0, 0, 255],
                        override_color: None,
                        opacity: 0.5,
                    },
                    even_odd: false,
                }),
                stroke: None,
            }],
            paint_tracks: Vec::new(),
            paint_opacity_tracks: Vec::new(),
            opacity_groups: Vec::new(),
            transform_groups: Vec::new(),
        }],
    }
}

fn color() -> LottiePaintTrack {
    LottiePaintTrack {
        shape: 0,
        stroke: false,
        color: LottieTrack::Keyframes(vec![
            LottieKey {
                frame: 0.0,
                value: [1.0, 0.0, 0.0],
                easing: LottieEase::Linear,
            },
            LottieKey {
                frame: 30.0,
                value: [0.0, 1.0, 0.0],
                easing: LottieEase::Hold,
            },
        ]),
    }
}

fn project(artwork: LottieArtwork) -> Project {
    let duration = artwork.duration();
    let mut project = Project::default();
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

#[test]
fn legacy_paints_omit_tracks_and_only_authored_animation_requires_format27() {
    let art = artwork();
    art.validate().unwrap();
    let legacy = serde_json::to_value(&art).unwrap();
    assert!(legacy["layers"][0].get("paint_tracks").is_none());
    let loaded: LottieArtwork = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(loaded, art);
    assert_eq!(serde_json::to_value(&loaded).unwrap(), legacy);
    assert_eq!(project(loaded).required_version(), 22);

    let mut art = art;
    art.layers[0].opacity = LottieTrack::Static(50.0);
    assert_eq!(project(art.clone()).required_version(), 24);
    art.layers[0].paint_tracks.push(color());
    let project = project(art);
    assert_eq!(project.required_version(), 27);
    let json = project.to_json(None).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&json).unwrap()["version"],
        27
    );
    let loaded = Project::from_json(&json, None).unwrap();
    assert_eq!(loaded, project);
    assert_eq!(loaded.to_json(None).unwrap(), json);

    let mut nested = Project::default();
    nested
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(2.0),
                ClipSource::Group(Box::new(crate::Group::new(project.timeline.clone()))),
                Time::ZERO,
                Some(Time::from_seconds(2.0)),
            ),
        )
        .unwrap();
    assert_eq!(nested.required_version(), 27);
    assert_eq!(
        Project::from_json(&nested.to_json(None).unwrap(), None).unwrap(),
        nested
    );
}

#[test]
fn authored_paint_sampling_preserves_opacity_and_override_reset_restores_animation() {
    let mut art = artwork();
    art.layers[0].paint_tracks.push(color());
    art.validate().unwrap();
    for (frame, expected) in [
        (-5.0, [255, 0, 0, 255]),
        (15.0, [128, 128, 0, 255]),
        (30.0, [0, 255, 0, 255]),
        (99.0, [0, 255, 0, 255]),
    ] {
        let paint = art.layers[0].paint_at(0, false, frame).unwrap();
        assert_eq!(paint.color(), expected);
        assert_eq!(paint.opacity, 0.5);
    }
    assert!(art.layers[0].paint_at(0, false, f64::NAN).is_none());
    art.layers[0].shapes[0]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .original[3] = 77;
    assert_eq!(
        art.layers[0].paint_at(0, false, 15.0).unwrap().color()[3],
        77
    );
    art.layers[0].shapes[0]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .original[3] = 255;
    let authored = art.layers[0].paint_tracks.clone();
    art.layers[0].shapes[0]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = Some([7, 8, 9, 100]);
    for frame in [0.0, 15.0, 30.0] {
        assert_eq!(
            art.layers[0].paint_at(0, false, frame).unwrap().color(),
            [7, 8, 9, 100]
        );
    }
    art.layers[0].shapes[0]
        .fill
        .as_mut()
        .unwrap()
        .paint
        .override_color = None;
    assert_eq!(
        art.layers[0].paint_at(0, false, 15.0).unwrap().color(),
        [128, 128, 0, 255]
    );
    assert_eq!(art.layers[0].paint_tracks, authored);
}

#[test]
fn invalid_paint_slots_channels_and_combined_key_budget_refuse_persistence() {
    let base = artwork();
    for invalid in 0..6 {
        let mut art = base.clone();
        let mut track = color();
        match invalid {
            0 => track.shape = 1,
            1 => track.stroke = true,
            2 => track.color = LottieTrack::Static([1.0, 0.0, 0.0]),
            3 => {
                if let LottieTrack::Keyframes(keys) = &mut track.color {
                    keys[0].value[0] = f64::NAN;
                }
            }
            4 => {
                if let LottieTrack::Keyframes(keys) = &mut track.color {
                    keys[1].frame = 0.0;
                }
            }
            _ => art.layers[0].paint_tracks.push(track.clone()),
        }
        art.layers[0].paint_tracks.push(track);
        assert!(art.validate().is_err(), "case {invalid}");
        assert!(project(art).to_json(None).is_err(), "case {invalid}");
    }
    let mut art = base;
    let mut track = color();
    track.color = LottieTrack::Keyframes(
        (0..MAX_LOTTIE_KEYS)
            .map(|frame| LottieKey {
                frame: frame as f64,
                value: [1.0, 0.0, 0.0],
                easing: LottieEase::Hold,
            })
            .collect(),
    );
    art.layers[0].paint_tracks.push(track);
    art.validate().unwrap();
    art.layers[0].transform.rotation = LottieTrack::Keyframes(vec![LottieKey {
        frame: 0.0,
        value: 0.0,
        easing: LottieEase::Hold,
    }]);
    assert!(
        art.validate().is_err(),
        "paint and transform tracks share the global budget"
    );

    let mut art = artwork();
    art.layers[0].paint_tracks.push(color());
    let json = project(art).to_json(None).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value["timeline"]["tracks"][0]["clips"][0]["source"]["Lottie"]["layers"][0]["paint_tracks"]
        [0]["color"]["Keyframes"][0]["value"][0] = serde_json::json!(2.0);
    assert!(Project::from_json(&value.to_string(), None).is_err());
}
