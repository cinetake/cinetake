use super::*;
use crate::{Clip, ClipSource, Group, Project, Time};
use std::sync::Arc;

fn artwork() -> SvgArtwork {
    serde_json::from_str(r#"{"name":"old","viewport":[16,8],"shapes":[{"path":[{"Move":[0.0,0.0]},{"Line":[16.0,0.0]},{"Line":[16.0,8.0]},{"Line":[0.0,8.0]},"Close"],"transform":[1.0,0.0,0.0,1.0,0.0,0.0],"fill":{"paint":{"original":[255,0,0,255],"opacity":1.0},"even_odd":false},"stroke":null}]}"#).unwrap()
}
fn linear_mut(gradient: &mut SvgGradient) -> &mut SvgLinearGradient {
    match gradient {
        SvgGradient::Linear(value) => value,
        SvgGradient::Radial(_) => panic!("linear fixture"),
    }
}

fn gradient() -> SvgLinearGradient {
    SvgLinearGradient {
        start: [0.0, 0.0],
        end: [16.0, 0.0],
        spread: Default::default(),
        stops: vec![
            SvgGradientStop {
                opacity: None,
                offset: 0.0,
                original: [255, 0, 0, 255],
                override_color: None,
            },
            SvgGradientStop {
                opacity: None,
                offset: 1.0,
                original: [0, 0, 255, 255],
                override_color: None,
            },
        ],
    }
}
fn with_gradient() -> SvgArtwork {
    let mut art = artwork();
    art.gradients.push(gradient().into());
    art.shapes[0].fill.as_mut().unwrap().paint = SvgPaint {
        original: [255; 4],
        override_color: None,
        opacity: 1.0,
        gradient: Some(0),
    };
    art
}
fn project(art: SvgArtwork) -> Project {
    let mut p = Project::default();
    p.timeline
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
    p
}

#[test]
fn gradient36_is_used_only_owned_per_paint_and_nested_roundtrips_legacy_bytes() {
    let old = artwork();
    let bytes = serde_json::to_string(&old).unwrap();
    assert!(!bytes.contains("gradient"));
    assert_eq!(
        serde_json::to_string(&serde_json::from_str::<SvgArtwork>(&bytes).unwrap()).unwrap(),
        bytes
    );
    assert_eq!(project(old).required_version(), 21);
    let mut art = with_gradient();
    art.validate().unwrap();
    assert!(art.uses_gradients());
    art.shapes.push(art.shapes[0].clone());
    art.shapes[1].fill.as_mut().unwrap().paint.gradient = Some(1);
    art.gradients.push(art.gradients[0].clone());
    art.gradients[0].stops_mut()[0].override_color = Some([0, 255, 0, 255]);
    assert_eq!(art.gradients[0].stops()[0].color(), [0, 255, 0, 255]);
    assert_eq!(art.gradients[1].stops()[0].color(), [255, 0, 0, 255]);
    art.validate().unwrap();
    let inner = project(art);
    assert_eq!(inner.required_version(), 36);
    let mut outer = Project::default();
    outer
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
    let saved = outer.to_json(None).unwrap();
    assert_eq!(Project::from_json(&saved, None).unwrap(), outer);
    assert_eq!(
        Project::from_json(&saved, None)
            .unwrap()
            .to_json(None)
            .unwrap(),
        saved
    );
    let mut bad: serde_json::Value = serde_json::from_str(&saved).unwrap();
    bad["version"] = 35.into();
    assert!(
        Project::from_json(&bad.to_string(), None)
            .unwrap_err()
            .to_string()
            .contains("require format 36")
    );
}

#[test]
fn gradient_bounds_references_canonical_paints_and_lottie_refs_refuse_before_render() {
    let good = with_gradient();
    for case in 0..17 {
        let mut bad = good.clone();
        match case {
            0 => bad.gradients.clear(),
            1 => bad.gradients.push(gradient().into()),
            2 => bad.shapes.push(bad.shapes[0].clone()),
            3 => bad.shapes[0].fill.as_mut().unwrap().paint.original = [0, 0, 0, 255],
            4 => bad.shapes[0].fill.as_mut().unwrap().paint.override_color = Some([255; 4]),
            5 => linear_mut(&mut bad.gradients[0]).start[0] = f64::NAN,
            6 => linear_mut(&mut bad.gradients[0]).end = [0.0, 0.0],
            7 => linear_mut(&mut bad.gradients[0]).end = [0.999e-6, 0.0],
            8 => {
                linear_mut(&mut bad.gradients[0]).start = [999999.0, 0.0];
                linear_mut(&mut bad.gradients[0]).end = [999999.001, 0.0];
            }
            9 => bad.gradients[0].stops_mut()[0].offset = 0.01,
            10 => bad.gradients[0].stops_mut()[1].offset = 0.99,
            11 => bad.gradients[0].stops_mut()[0].original[3] = 254,
            12 => bad.gradients[0].stops_mut()[0].override_color = Some([0, 0, 0, 254]),
            14 => bad.shapes[0].transform = [0.0; 6],
            15 => bad.shapes[0].transform = [1.0, 1.0, 1.0, 1.0 + 1e-8, 0.0, 0.0],
            16 => bad.shapes[0].transform = [1.0, 1.0, 1.0, 1.0 + 1e-6, 0.0, 0.0],
            _ => bad.gradients[0]
                .stops_mut()
                .splice(
                    1..1,
                    [
                        SvgGradientStop {
                            opacity: None,
                            offset: 0.5,
                            original: [255; 4],
                            override_color: None,
                        },
                        SvgGradientStop {
                            opacity: None,
                            offset: 0.5 + 1e-12,
                            original: [255; 4],
                            override_color: None,
                        },
                    ],
                )
                .for_each(drop),
        }
        assert!(bad.validate().is_err(), "case{case}");
        assert!(project(bad).to_json(None).is_err(), "case{case}");
    }
    let mut small = good.clone();
    linear_mut(&mut small.gradients[0]).end = [1e-6, 0.0];
    small.viewport = [8192, 8192];
    small.validate().unwrap();
    let mut solid = artwork();
    solid.shapes[0].transform = [0.0; 6];
    solid.validate().unwrap();
    let mut wire = serde_json::to_value(&good).unwrap();
    wire["gradients"][0]["stops"] = serde_json::json!(vec![
        SvgGradientStop {
            opacity: None,
            offset: 0.0,
            original: [255; 4],
            override_color: None
        };
        MAX_SVG_GRADIENT_STOPS + 1
    ]);
    assert!(serde_json::from_value::<SvgArtwork>(wire).is_err());
    let mut wire = serde_json::to_value(&good).unwrap();
    wire["gradients"] = serde_json::json!(vec![gradient(); MAX_SVG_GRADIENTS + 1]);
    assert!(serde_json::from_value::<SvgArtwork>(wire).is_err());
    let lottie = crate::lottie::LottieArtwork {
        name: "No gradient table in Lottie".into(),
        viewport: [16, 8],
        frame_rate: crate::FrameRate::FPS_30,
        in_frame: 0,
        out_frame: 30,
        layers: vec![crate::lottie::LottieLayer {
            in_frame: 0.0,
            out_frame: 30.0,
            transform: Default::default(),
            opacity: crate::lottie::LottieTrack::Static(100.0),
            shapes: good.shapes,
            paint_tracks: Vec::new(),
            paint_opacity_tracks: Vec::new(),
            opacity_groups: Vec::new(),
            transform_groups: Vec::new(),
        }],
    };
    assert!(
        lottie
            .validate()
            .unwrap_err()
            .to_string()
            .contains("gradient paint is unsupported")
    );
}

#[test]
fn gradient_spread37_omits_default_pad_preserves36_and_nested_persistence() {
    let old = r#"{"start":[0.0,0.0],"end":[16.0,0.0],"stops":[{"offset":0.0,"original":[255,0,0,255]},{"offset":1.0,"original":[0,0,255,255]}]}"#;
    let decoded: SvgLinearGradient = serde_json::from_str(old).unwrap();
    assert_eq!(decoded.spread, SvgGradientSpread::Pad);
    assert!(decoded.spread.is_pad());
    assert_eq!(
        serde_json::to_string(&decoded).unwrap(),
        old,
        "old Pad bytes have no new field"
    );
    let mut explicit: serde_json::Value = serde_json::from_str(old).unwrap();
    explicit["spread"] = "pad".into();
    assert_eq!(
        serde_json::from_value::<SvgLinearGradient>(explicit).unwrap(),
        decoded
    );
    let pad = with_gradient();
    assert!(!pad.uses_gradient_spread());
    let saved_pad = project(pad).to_json(None).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&saved_pad).unwrap()["version"],
        36
    );
    assert!(!saved_pad.contains("\"spread\""));
    assert_eq!(
        Project::from_json(&saved_pad, None)
            .unwrap()
            .to_json(None)
            .unwrap(),
        saved_pad
    );
    for (spread, wire) in [
        (SvgGradientSpread::Pad, "pad"),
        (SvgGradientSpread::Reflect, "reflect"),
        (SvgGradientSpread::Repeat, "repeat"),
    ] {
        assert_eq!(serde_json::to_value(spread).unwrap(), wire);
        assert_eq!(
            serde_json::from_value::<SvgGradientSpread>(wire.into()).unwrap(),
            spread
        );
        if spread.is_pad() {
            continue;
        }
        let mut art = with_gradient();
        linear_mut(&mut art.gradients[0]).spread = spread;
        art.validate().unwrap();
        assert!(art.uses_gradient_spread());
        let inner = project(art);
        assert_eq!(inner.required_version(), 37);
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
        assert_eq!(nested.required_version(), 37);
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
        lower["version"] = 36.into();
        assert!(
            Project::from_json(&lower.to_string(), None)
                .unwrap_err()
                .to_string()
                .contains("require format 37")
        );
    }
    for invalid in [
        serde_json::json!("mirror"),
        serde_json::json!("Reflect"),
        serde_json::json!("repeat "),
        serde_json::Value::Null,
        serde_json::json!(1),
    ] {
        let mut wire: serde_json::Value = serde_json::from_str(old).unwrap();
        wire["spread"] = invalid;
        assert!(serde_json::from_value::<SvgLinearGradient>(wire).is_err());
    }
    assert_eq!(Project::default().required_version(), 1);
    assert_eq!(project(artwork()).required_version(), 21);
}
