//! Bounded untagged radial persistence and actual raster-domain qualification.
use super::*;
use crate::{Clip, ClipSource, Group, Project, Time};
use std::sync::Arc;

fn radial() -> SvgRadialGradient {
    SvgRadialGradient {
        center: [4.0, 4.0],
        focal: None,
        radius: 4.0,
        spread: Default::default(),
        stops: vec![
            SvgGradientStop {
                opacity: None,
                offset: 0.0,
                original: [0, 0, 0, 255],
                override_color: None,
            },
            SvgGradientStop {
                opacity: None,
                offset: 1.0,
                original: [255; 4],
                override_color: None,
            },
        ],
    }
}
fn artwork() -> SvgArtwork {
    SvgArtwork {
        clip_rects: Vec::new(),
        name: "Generated radial".into(),
        viewport: [16, 8],
        opacity_groups: Vec::new(),
        gradients: vec![radial().into()],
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
fn project(art: SvgArtwork) -> Project {
    let mut project = Project::default();
    project
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                ClipSource::Svg(Arc::new(art)),
                Time::ZERO,
                None,
            ),
        )
        .unwrap();
    project
}

#[test]
fn radial39_is_used_only_nested_and_old_linear_untagged_bytes_remain_exact() {
    let old = r#"{"start":[0.0,0.0],"end":[16.0,0.0],"stops":[{"offset":0.0,"original":[0,0,0,255]},{"offset":1.0,"original":[255,255,255,255]}]}"#;
    let linear: SvgGradient = serde_json::from_str(old).unwrap();
    assert!(linear.as_linear().is_some());
    assert!(linear.as_radial().is_none());
    assert_eq!(serde_json::to_string(&linear).unwrap(), old);
    let mut old_art = artwork();
    old_art.gradients[0] = linear;
    assert_eq!(project(old_art).required_version(), 36);
    assert_eq!(Project::default().required_version(), 1);
    let art = artwork();
    art.validate().unwrap();
    assert!(art.uses_radial_gradients());
    let wire = serde_json::to_string(&art.gradients[0]).unwrap();
    assert!(wire.contains(r#""center""#));
    assert!(wire.contains(r#""radius""#));
    assert!(!wire.contains(r#""start""#));
    assert!(!wire.contains(r#""spread""#));
    assert_eq!(
        serde_json::to_string(&serde_json::from_str::<SvgGradient>(&wire).unwrap()).unwrap(),
        wire
    );
    let inner = project(art);
    assert_eq!(inner.required_version(), 39);
    let mut nested = Project::default();
    nested
        .timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                Time::from_seconds(1.0),
                ClipSource::Group(Box::new(Group::new(inner.timeline))),
                Time::ZERO,
                Some(Time::from_seconds(1.0)),
            ),
        )
        .unwrap();
    assert_eq!(nested.required_version(), 39);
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
    lower["version"] = 38.into();
    assert!(
        Project::from_json(&lower.to_string(), None)
            .unwrap_err()
            .to_string()
            .contains("require format 39")
    );
}

#[test]
fn radial_streaming_bounds_disjoint_fields_and_checked_f32_circle_transforms_refuse() {
    let valid = radial();
    let wire = serde_json::to_string(&SvgGradient::from(valid.clone())).unwrap();
    for bad in [
        wire.replace(r#""radius":4.0"#, r#""radius":4.0,"start":[0,0]"#),
        wire.replace(r#""radius":4.0,"#, ""),
        wire.replace(r#""center":[4.0,4.0],"#, ""),
        wire.replace(r#""center":"#, r#""unknown":"#),
        wire.replace(r#""radius":4.0"#, r#""radius":4.0,"radius":4.0"#),
    ] {
        assert!(serde_json::from_str::<SvgGradient>(&bad).is_err(), "{bad}");
    }
    // Return before reading unknown/duplicate/mixed values, rather than buffering
    // an arbitrary untagged Content subtree (these tails deliberately are invalid).
    for (input, error) in [
        ("{\"unknown\":[unread", "unknown field"),
        ("{\"center\":[0,0],\"center\":[unread", "duplicate field"),
        ("{\"center\":[0,0],\"start\":[unread", "mixed SVG gradient"),
    ] {
        assert!(
            serde_json::from_str::<SvgGradient>(input)
                .unwrap_err()
                .to_string()
                .contains(error)
        );
    }
    let stops = serde_json::to_string(&vec![valid.stops[0]; MAX_SVG_GRADIENT_STOPS + 1]).unwrap();
    let tail = format!(
        "{{\"center\":[0,0],\"radius\":4,\"stops\":{},unread",
        &stops[..stops.len() - 1]
    );
    assert!(
        serde_json::from_str::<SvgGradient>(&tail)
            .unwrap_err()
            .to_string()
            .contains("SVG gradient entry count")
    );
    let mut table = serde_json::to_value(artwork()).unwrap();
    table["gradients"] = serde_json::json!(vec![
        SvgGradient::from(valid.clone());
        MAX_SVG_GRADIENTS + 1
    ]);
    assert!(serde_json::from_value::<SvgArtwork>(table).is_err());
    for radius in [
        f64::NAN,
        f64::INFINITY,
        -1.0,
        0.0,
        1_000_001.0,
        f64::MIN_POSITIVE,
    ] {
        let mut bad = valid.clone();
        bad.radius = radius;
        assert!(bad.validate().is_err());
    }
    let mut bad = valid.clone();
    bad.center[0] = f64::NAN;
    assert!(bad.validate().is_err());
    let mut bad = valid.clone();
    bad.stops[0].original[3] = 254;
    assert!(bad.validate().is_err());
    let mut bad = valid.clone();
    bad.stops.insert(
        1,
        SvgGradientStop {
            opacity: None,
            offset: 0.5,
            original: [255; 4],
            override_color: None,
        },
    );
    bad.stops.insert(
        2,
        SvgGradientStop {
            opacity: None,
            offset: 0.5 + 1e-12,
            original: [255; 4],
            override_color: None,
        },
    );
    assert!(bad.validate().is_err());
    for transform in [[0.0; 6], [1.0, 1.0, 1.0, 1.0 + 1e-6, 0.0, 0.0]] {
        assert!(valid.validate_for_shape(transform, [16, 8]).is_err());
    }
    let mut small = valid;
    small.center = [0.0; 2];
    small.radius = 0.125;
    assert!(small.validate().is_ok());
    assert!(
        small
            .validate_for_shape([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], [8192, 8192])
            .is_err()
    );
    small.radius = 0.126;
    assert!(
        small
            .validate_for_shape([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], [8192, 8192])
            .is_ok()
    );
}
