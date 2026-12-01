//! Layer-opacity data must survive save/reopen without upgrading opaque artwork.
use std::sync::Arc;

use ct_model::lottie::{LottieArtwork, LottieEase, LottieKey, LottieLayer, LottieTrack};
use ct_model::svg::{SvgCommand, SvgFill, SvgPaint, SvgShape};
use ct_model::{Clip, ClipSource, FrameRate, Group, Project, Time};

fn project(opacity: LottieTrack<f64>) -> Project {
    let artwork = LottieArtwork {
        name: "Owned opacity persistence fixture".into(),
        viewport: [16, 16],
        frame_rate: FrameRate::FPS_30,
        in_frame: 0,
        out_frame: 30,
        layers: vec![LottieLayer {
            in_frame: 0.0,
            out_frame: 30.0,
            transform: Default::default(),
            opacity,
            paint_tracks: Vec::new(),
            paint_opacity_tracks: Vec::new(),
            opacity_groups: Vec::new(),
            transform_groups: Vec::new(),
            shapes: vec![SvgShape {
                path: vec![
                    SvgCommand::Move([2.0, 2.0]),
                    SvgCommand::Line([14.0, 2.0]),
                    SvgCommand::Line([14.0, 14.0]),
                    SvgCommand::Close,
                ],
                transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                fill: Some(SvgFill {
                    paint: SvgPaint {
                        original: [255, 0, 0, 255],
                        override_color: None,
                        opacity: 1.0,
                        gradient: None,
                    },
                    even_odd: false,
                }),
                stroke: None,
            }],
        }],
    };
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
fn opaque_lottie_keeps_format22_and_omits_the_new_layer_field() {
    assert_eq!(Project::default().required_version(), 1);
    let project = project(LottieTrack::Static(100.0));
    assert_eq!(project.required_version(), 22);
    let json = project.to_json(None).unwrap();
    let data: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(data["version"], 22);
    assert!(
        data.pointer("/timeline/tracks/0/clips/0/source/Lottie/layers/0/opacity")
            .is_none()
    );
    let loaded = Project::from_json(&json, None).unwrap();
    assert_eq!(loaded, project);
    assert_eq!(loaded.to_json(None).unwrap(), json);
}

#[test]
fn static_and_keyframed_layer_opacity_use_format24_in_root_and_nested_clips() {
    for opacity in [
        LottieTrack::Static(50.0),
        LottieTrack::Keyframes(vec![
            LottieKey {
                frame: 0.0,
                value: 100.0,
                easing: LottieEase::Linear,
            },
            LottieKey {
                frame: 30.0,
                value: 100.0,
                easing: LottieEase::Hold,
            },
        ]),
    ] {
        let project = project(opacity);
        assert_eq!(project.required_version(), 24);
        let json = project.to_json(None).unwrap();
        let data: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(data["version"], 24);
        assert!(
            data.pointer("/timeline/tracks/0/clips/0/source/Lottie/layers/0/opacity")
                .is_some()
        );
        assert_eq!(Project::from_json(&json, None).unwrap(), project);

        let mut nested = Project::default();
        nested
            .timeline
            .insert_clip(
                0,
                Clip::new(
                    Time::ZERO,
                    Time::from_seconds(1.0),
                    ClipSource::Group(Box::new(Group::new(project.timeline.clone()))),
                    Time::ZERO,
                    Some(Time::from_seconds(1.0)),
                ),
            )
            .unwrap();
        assert_eq!(nested.required_version(), 24);
        let json = nested.to_json(None).unwrap();
        assert_eq!(Project::from_json(&json, None).unwrap(), nested);
    }
}

#[test]
fn invalid_layer_opacity_cannot_be_saved_or_admitted_from_project_json() {
    for invalid in [-1.0, 101.0, f64::NAN, f64::INFINITY] {
        assert!(project(LottieTrack::Static(invalid)).to_json(None).is_err());
    }
    let json = project(LottieTrack::Static(50.0)).to_json(None).unwrap();
    for invalid in [-1.0, 101.0] {
        let mut data: serde_json::Value = serde_json::from_str(&json).unwrap();
        data["timeline"]["tracks"][0]["clips"][0]["source"]["Lottie"]["layers"][0]["opacity"]["Static"] =
            serde_json::json!(invalid);
        assert!(Project::from_json(&data.to_string(), None).is_err());
    }
}
