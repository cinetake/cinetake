//! Optional point-focus persistence and bounded streaming/actual-f32 admission.
use super::*;
use crate::{Clip, ClipSource, Group, Project, Time};
use std::sync::Arc;

const OLD_RADIAL: &str = r#"{"center":[40.0,32.0],"radius":32.0,"stops":[{"offset":0.0,"original":[255,0,0,255]},{"offset":1.0,"original":[0,0,255,255]}]}"#;

fn radial(focal: Option<[f64; 2]>) -> SvgRadialGradient {
    let mut radial: SvgRadialGradient = serde_json::from_str(OLD_RADIAL).unwrap();
    radial.focal = focal;
    radial
}
fn artwork(focal: Option<[f64; 2]>) -> SvgArtwork {
    SvgArtwork {
        clip_rects: Vec::new(),
        name: "Generated point focus".into(),
        viewport: [80, 64],
        gradients: vec![radial(focal).into()],
        opacity_groups: Vec::new(),
        shapes: vec![SvgShape {
            path: vec![
                SvgCommand::Move([0.0, 0.0]),
                SvgCommand::Line([80.0, 0.0]),
                SvgCommand::Line([80.0, 64.0]),
                SvgCommand::Line([0.0, 64.0]),
                SvgCommand::Close,
            ],
            transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            fill: Some(SvgFill {
                paint: SvgPaint {
                    original: [255; 4],
                    override_color: None,
                    opacity: 1.0,
                    gradient: Some(0),
                },
                even_odd: false,
            }),
            stroke: None,
        }],
    }
}
fn project(artwork: SvgArtwork) -> Project {
    let mut project = Project::default();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Svg(Arc::new(artwork)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project
}

#[test]
fn radial_focal40_is_used_only_nested_and_omitted_concentric39_bytes_remain_exact() {
    let old: SvgGradient = serde_json::from_str(OLD_RADIAL).unwrap();
    assert_eq!(old.as_radial().unwrap().focal, None);
    assert_eq!(serde_json::to_string(&old).unwrap(), OLD_RADIAL);
    assert_eq!(serde_json::to_string(&radial(None)).unwrap(), OLD_RADIAL);
    let old_project = project(artwork(None));
    assert_eq!(old_project.required_version(), 39);
    assert!(!old_project.to_json(None).unwrap().contains("focal"));
    assert_eq!(Project::default().required_version(), 1);
    let art = artwork(Some([32.0, 32.0]));
    art.validate().unwrap();
    assert!(art.uses_radial_focal());
    assert_eq!(
        art.gradients[0].as_radial().unwrap().normalized_focal(),
        Some([-0.25, 0.0])
    );
    let inner = project(art.clone());
    assert_eq!(inner.required_version(), 40);
    let mut nested = Project::default();
    nested
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Group(Box::new(Group::new(inner.timeline))),
                Time::ZERO,
                Some(Time::from_millis(1000)),
            ),
        )
        .unwrap();
    assert_eq!(nested.required_version(), 40);
    let saved = nested.to_json(None).unwrap();
    assert_eq!(Project::from_json(&saved, None).unwrap(), nested);
    assert_eq!(
        Project::from_json(&saved, None)
            .unwrap()
            .to_json(None)
            .unwrap(),
        saved
    );
    let mut lower: serde_json::Value = serde_json::from_str(&saved).unwrap();
    for version in [39, 38] {
        lower["version"] = version.into();
        assert!(
            Project::from_json(&lower.to_string(), None)
                .unwrap_err()
                .to_string()
                .contains("focus requires format 40")
        );
    }
    let mut centered = art;
    let SvgGradient::Radial(radial) = &mut centered.gradients[0] else {
        panic!()
    };
    radial.focal = Some(radial.center);
    assert_eq!(radial.normalized_focal(), Some([0.0, 0.0]));
    centered.validate().unwrap();
    assert_eq!(
        project(centered.clone()).required_version(),
        40,
        "an explicit new field is not silently discarded"
    );
    let SvgGradient::Radial(radial) = &mut centered.gradients[0] else {
        panic!()
    };
    radial.focal = None;
    assert_eq!(
        project(centered).to_json(None).unwrap(),
        old_project.to_json(None).unwrap()
    );
    let clone = nested.clone();
    assert_eq!(
        clone, nested,
        "authored focus and stop ownership survive normal history snapshots"
    );
}

#[test]
fn radial_focal_streaming_pairs_f64_and_actual_f32_limits_refuse_without_clamping() {
    let old: serde_json::Value = serde_json::from_str(OLD_RADIAL).unwrap();
    for invalid in [
        serde_json::Value::Null,
        serde_json::json!([32.0]),
        serde_json::json!([32.0, 32.0, 32.0]),
        serde_json::json!({"x":32.0,"y":32.0}),
        serde_json::json!("32,32"),
    ] {
        let mut wire = old.clone();
        wire["focal"] = invalid;
        assert!(serde_json::from_value::<SvgGradient>(wire.clone()).is_err());
        assert!(serde_json::from_value::<SvgRadialGradient>(wire).is_err());
    }
    for (wire, error) in [
        ("{\"focal\":[0,0],\"focal\":[unread", "duplicate field"),
        ("{\"focal\":[0,0],\"start\":[unread", "mixed SVG gradient"),
        ("{\"start\":[0,0],\"focal\":[unread", "mixed SVG gradient"),
        ("{\"fr\":[unread", "unknown field"),
    ] {
        assert!(
            serde_json::from_str::<SvgGradient>(wire)
                .unwrap_err()
                .to_string()
                .contains(error)
        );
    }
    let mut missing = old.clone();
    missing["focal"] = serde_json::json!([32.0, 32.0]);
    missing.as_object_mut().unwrap().remove("center");
    assert!(serde_json::from_value::<SvgGradient>(missing).is_err());
    let mut crowded = old;
    crowded["focal"] = serde_json::json!([32.0, 32.0]);
    crowded["stops"] = serde_json::json!(vec![radial(None).stops[0]; MAX_SVG_GRADIENT_STOPS + 1]);
    assert!(serde_json::from_value::<SvgGradient>(crowded).is_err());

    for focal in [
        [64.0 + 1e-9, 32.0],
        [72.0, 32.0],
        [1_000_001.0, 0.0],
        [f64::NAN, 32.0],
        [32.0, f64::INFINITY],
    ] {
        let bad = radial(Some(focal));
        assert!(bad.normalized_focal().is_none());
        assert!(bad.validate().is_err());
        assert!(bad.shader_basis().is_none());
    }
    let boundary = radial(Some([64.0, 32.0]));
    // Exactly0.75*r means x=64 with center40/r32, so it is admitted.
    assert_eq!(boundary.normalized_focal(), Some([0.75, 0.0]));
    boundary
        .validate_for_shape([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], [80, 64])
        .unwrap();
    assert!(radial(Some([64.0 + 1e-9, 32.0])).validate().is_err());
    let mut rounded = radial(Some([0.45, 0.6]));
    rounded.center = [0.0, 0.0];
    rounded.radius = 1.0;
    assert!(0.45_f64.hypot(0.6) <= 0.75);
    assert!(f64::from(0.45_f32).hypot(f64::from(0.6_f32)) > 0.75);
    assert!(
        rounded.normalized_focal().is_none(),
        "actual f32 focus must fit too"
    );
    let threshold = 1.0_f32 / 4096.0;
    for length in [
        f64::MIN_POSITIVE,
        f64::from(threshold),
        f64::from(f32::from_bits(threshold.to_bits() - 1)),
    ] {
        rounded.focal = Some([length, 0.0]);
        assert!(
            rounded.validate().is_err(),
            "authored nonzero must not take a concentric approximation"
        );
    }
    rounded.focal = Some([f64::from(f32::from_bits(threshold.to_bits() + 1)), 0.0]);
    rounded.validate().unwrap();
    rounded.focal = Some(rounded.center);
    assert_eq!(rounded.normalized_focal(), Some([0.0, 0.0]));
    rounded.validate().unwrap();
    let invalid_math = serde_json::json!({"center":[0.0,0.0],"radius":1.0,"focal":[1.0,0.0],"stops":rounded.stops});
    let decoded: SvgGradient = serde_json::from_value(invalid_math).unwrap();
    assert!(
        decoded.validate().is_err(),
        "typed decoding preserves the old parse-vs-validation boundary"
    );
}
