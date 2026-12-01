use super::*;
use std::sync::Arc;

#[test]
fn dash_persistence_keeps_legacy_bytes_and_bounds_new_state_and_total_work() {
    let old = r#"{"paint":{"original":[255,0,0,255],"opacity":1.0},"width":2.0,"cap":"Butt","join":"Miter","miter_limit":4.0}"#;
    let solid: SvgStroke = serde_json::from_str(old).unwrap();
    assert!(solid.dash.is_none());
    assert_eq!(serde_json::to_string(&solid).unwrap(), old);
    let pattern = SvgDash::new(&[4.0, 2.0, 1.0], -2.0).unwrap();
    assert_eq!(pattern.lengths(), &[4.0, 2.0, 1.0]);
    assert_eq!(pattern.normalized_count(), 6);
    assert_eq!(pattern.offset(), 12.0);
    let stroke = SvgStroke {
        dash: Some(pattern),
        ..solid
    };
    let bytes = serde_json::to_string(&stroke).unwrap();
    assert_eq!(serde_json::from_str::<SvgStroke>(&bytes).unwrap(), stroke);
    let shape = SvgShape {
        path: vec![SvgCommand::Move([4.0, 8.0]), SvgCommand::Line([60.0, 8.0])],
        transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        fill: None,
        stroke: Some(stroke),
    };
    let mut art = SvgArtwork {
        clip_rects: Vec::new(),
        gradients: Vec::new(),
        name: "Dashed".into(),
        viewport: [64, 32],
        opacity_groups: Vec::new(),
        shapes: vec![shape],
    };
    let mut project = crate::Project::default();
    project
        .timeline
        .insert_clip(
            0,
            crate::Clip::new(
                crate::Time::ZERO,
                crate::Time::from_millis(1000),
                crate::ClipSource::Svg(Arc::new(art.clone())),
                crate::Time::ZERO,
                None,
            ),
        )
        .unwrap();
    assert_eq!(project.required_version(), 29);
    let saved = project.to_json(None).unwrap();
    assert_eq!(crate::Project::from_json(&saved, None).unwrap(), project);
    for values in [
        vec![],
        vec![0.0, 0.0],
        vec![-1.0, 1.0],
        vec![f64::INFINITY, 1.0],
        vec![1.0; 33],
    ] {
        assert!(SvgDash::new(&values, 0.0).is_err());
    }
    assert!(SvgDash::new(&[1.0, 1.0], f64::NAN).is_err());
    let too_many = format!(
        r#"{{"lengths":[{}]}}"#,
        std::iter::repeat_n("1", 33).collect::<Vec<_>>().join(",")
    );
    assert!(serde_json::from_str::<SvgDash>(&too_many).is_err());
    assert!(serde_json::from_str::<SvgDash>(r#"{"lengths":[1,1],"extra":1}"#).is_err());
    for value in [
        r#"{"lengths":[1,1],"offset":-1}"#,
        r#"{"lengths":[1,1],"offset":2}"#,
        r#"{"lengths":[-0.0,1]}"#,
    ] {
        assert!(serde_json::from_str::<SvgDash>(value).is_err(), "{value}");
    }
    art.shapes[0].stroke.as_mut().unwrap().dash =
        Some(SvgDash::new(&[0.000001, 0.0], 0.0).unwrap());
    assert!(
        art.validate()
            .unwrap_err()
            .to_string()
            .contains("dash work")
    );
    art.shapes[0].stroke.as_mut().unwrap().width = 0.0;
    assert!(
        art.validate().is_ok(),
        "zero-width strokes require no dash expansion"
    );
    art.shapes[0].stroke.as_mut().unwrap().width = 2.0;
    art.shapes[0].stroke.as_mut().unwrap().dash = Some(SvgDash::new(&[0.1, 0.1], 0.0).unwrap());
    art.shapes = vec![art.shapes[0].clone(); 512];
    assert!(
        art.validate()
            .unwrap_err()
            .to_string()
            .contains("dash work")
    );
    art.shapes
        .iter_mut()
        .for_each(|shape| shape.stroke.as_mut().unwrap().dash = None);
    assert!(
        art.validate().is_ok(),
        "solid geometry keeps its old admission"
    );
}

#[test]
fn shared_lottie_dash_state_keeps_group_version_and_bounds_total_layer_work() {
    use crate::lottie::{
        LottieArtwork, LottieLayer, LottieOpacityGroup, LottieTrack, LottieTransform,
    };

    let mut stroke: SvgStroke = serde_json::from_str(
        r#"{"paint":{"original":[255,0,0,255],"opacity":1.0},"width":2.0,"cap":"Butt","join":"Miter","miter_limit":4.0}"#,
    )
    .unwrap();
    stroke.dash = Some(SvgDash::new(&[4.0, 4.0], 0.0).unwrap());
    let mut art = LottieArtwork {
        name: "Shared group and dash".into(),
        viewport: [64, 32],
        frame_rate: crate::FrameRate::new(10, 1),
        in_frame: 0,
        out_frame: 10,
        layers: vec![LottieLayer {
            transform_groups: Vec::new(),
            in_frame: 0.0,
            out_frame: 10.0,
            transform: LottieTransform::default(),
            opacity: LottieTrack::Static(100.0),
            shapes: vec![SvgShape {
                path: vec![SvgCommand::Move([4.0, 8.0]), SvgCommand::Line([60.0, 8.0])],
                transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                fill: None,
                stroke: Some(stroke),
            }],
            paint_tracks: Vec::new(),
            paint_opacity_tracks: Vec::new(),
            opacity_groups: vec![LottieOpacityGroup {
                first_shape: 0,
                end_shape: 1,
                opacity: 50.0,
                opacity_track: None,
            }],
        }],
    };
    let project = |art: LottieArtwork| {
        let duration = art.duration();
        let mut project = crate::Project::default();
        project
            .timeline
            .insert_clip(
                0,
                crate::Clip::new(
                    crate::Time::ZERO,
                    duration,
                    crate::ClipSource::Lottie(Arc::new(art)),
                    crate::Time::ZERO,
                    Some(duration),
                ),
            )
            .unwrap();
        project
    };
    let saved = project(art.clone());
    assert_eq!(saved.required_version(), 29);
    assert_eq!(
        crate::Project::from_json(&saved.to_json(None).unwrap(), None).unwrap(),
        saved
    );
    art.layers[0].shapes[0].stroke.as_mut().unwrap().dash = None;
    assert_eq!(project(art.clone()).required_version(), 28);
    art.layers[0].opacity_groups.clear();
    assert_eq!(project(art.clone()).required_version(), 22);

    // Each layer fits on its own. Only the total across both exceeds the limit.
    art.layers[0].shapes[0].stroke.as_mut().unwrap().dash =
        Some(SvgDash::new(&[0.001, 0.001], 0.0).unwrap());
    assert!(art.validate().is_ok());
    art.layers.push(art.layers[0].clone());
    assert!(
        art.validate()
            .unwrap_err()
            .to_string()
            .contains("dash work")
    );
}
