//! New scalar persistence/admission, independent of the opaque RGB override.
use super::*;
use crate::svg::{SvgArtwork, SvgCommand, SvgFill, SvgPaint, SvgShape};
use crate::{Clip, ClipSource, Group, Project, Time};
use std::sync::Arc;

const OLD_STOP: &str = r#"{"offset":0.0,"original":[255,0,0,255]}"#;

fn artwork(opacity: Option<f64>) -> SvgArtwork {
    let mut first: SvgGradientStop = serde_json::from_str(OLD_STOP).unwrap();
    first.opacity = opacity;
    SvgArtwork {
        clip_rects: Vec::new(),
        name: "Generated stop alpha".into(),
        viewport: [16, 8],
        opacity_groups: Vec::new(),
        gradients: vec![
            SvgLinearGradient {
                start: [0.0, 0.0],
                end: [16.0, 0.0],
                spread: Default::default(),
                stops: vec![
                    first,
                    SvgGradientStop {
                        offset: 1.0,
                        original: [0, 0, 255, 255],
                        override_color: None,
                        opacity: None,
                    },
                ],
            }
            .into(),
        ],
        shapes: vec![SvgShape {
            path: vec![
                SvgCommand::Move([0.0, 0.0]),
                SvgCommand::Line([16.0, 0.0]),
                SvgCommand::Line([16.0, 8.0]),
                SvgCommand::Line([0.0, 8.0]),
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
fn stop_opacity41_optional_bytes_finite_strict_scalar_bounds_nested_and_rgb_reset() {
    let old: SvgGradientStop = serde_json::from_str(OLD_STOP).unwrap();
    assert_eq!(old.opacity, None);
    assert_eq!(serde_json::to_string(&old).unwrap(), OLD_STOP);
    let old_project = project(artwork(None));
    let old_bytes = old_project.to_json(None).unwrap();
    assert_eq!(old_project.required_version(), 36);
    assert_eq!(
        Project::from_json(&old_bytes, None)
            .unwrap()
            .to_json(None)
            .unwrap(),
        old_bytes
    );
    for value in [0.0, 0.375, 1.0] {
        let art = artwork(Some(value));
        art.validate().unwrap();
        assert!(art.uses_stop_opacity());
        let used = project(art);
        assert_eq!(
            used.required_version(),
            41,
            "explicit Some1 is not normalized away"
        );
        let saved = used.to_json(None).unwrap();
        assert_eq!(Project::from_json(&saved, None).unwrap(), used);
        let mut lower: serde_json::Value = serde_json::from_str(&saved).unwrap();
        lower["version"] = 40.into();
        assert!(
            Project::from_json(&lower.to_string(), None)
                .unwrap_err()
                .to_string()
                .contains("stop opacity requires format 41")
        );
    }
    let mut nested = Project::default();
    nested
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_millis(1000),
                ClipSource::Group(Box::new(Group::new(project(artwork(Some(1.0))).timeline))),
                Time::ZERO,
                Some(Time::from_millis(1000)),
            ),
        )
        .unwrap();
    assert_eq!(nested.required_version(), 41);
    let saved = nested.to_json(None).unwrap();
    assert_eq!(Project::from_json(&saved, None).unwrap(), nested);
    let mut lower: serde_json::Value = serde_json::from_str(&saved).unwrap();
    lower["version"] = 40.into();
    assert!(Project::from_json(&lower.to_string(), None).is_err());
    for wire in [
        r#"{"offset":0,"original":[255,0,0,255],"opacity":null}"#,
        r#"{"offset":0,"original":[255,0,0,255],"opacity":"0.5"}"#,
        r#"{"offset":0,"original":[255,0,0,255],"opacity":true}"#,
        r#"{"offset":0,"original":[255,0,0,255],"opacity":0.5,"opacity":1}"#,
    ] {
        assert!(serde_json::from_str::<SvgGradientStop>(wire).is_err());
    }
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let de = serde::de::value::F64Deserializer::<serde::de::value::Error>::new(value);
        assert!(deserialize_stop_opacity(de).is_err());
        assert!(artwork(Some(value)).validate().is_err());
    }
    for value in [-0.01, 1.01] {
        let stop: SvgGradientStop = serde_json::from_str(&format!(
            r#"{{"offset":0,"original":[255,0,0,255],"opacity":{value}}}"#
        ))
        .unwrap();
        assert_eq!(stop.opacity, Some(value));
        assert!(
            artwork(stop.opacity).validate().is_err(),
            "finite decoding never clamps out-of-range values"
        );
    }
    let mut art = artwork(Some(0.375));
    let baseline = art.clone();
    let stop = &mut art.gradients[0].stops_mut()[0];
    stop.override_color = Some([0, 255, 0, 255]);
    assert_eq!(stop.color(), [0, 255, 0, 255]);
    assert_eq!(stop.opacity, Some(0.375));
    stop.override_color = None;
    assert_eq!(art, baseline);
    for original in [true, false] {
        let mut bad = baseline.clone();
        let stop = &mut bad.gradients[0].stops_mut()[0];
        if original {
            stop.original[3] = 254;
        } else {
            stop.override_color = Some([0, 255, 0, 254]);
        }
        assert!(
            bad.validate().is_err(),
            "stop alpha does not relax the opaque RGB constraints"
        );
    }
    art.gradients[0].stops_mut()[0].opacity = None;
    assert_eq!(project(art).to_json(None).unwrap(), old_bytes);
}
