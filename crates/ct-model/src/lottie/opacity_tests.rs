use super::*;
use crate::svg::{SvgCommand, SvgFill, SvgPaint};

fn artwork() -> LottieArtwork {
    LottieArtwork {
        name: "Layer opacity fixture".into(),
        viewport: [16, 8],
        frame_rate: FrameRate::new(30, 1),
        in_frame: 0,
        out_frame: 60,
        layers: vec![LottieLayer {
            in_frame: 0.0,
            out_frame: 60.0,
            transform: LottieTransform::default(),
            opacity: opaque_layer(),
            paint_tracks: Vec::new(),
            paint_opacity_tracks: Vec::new(),
            opacity_groups: Vec::new(),
            transform_groups: Vec::new(),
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
                        original: [255; 4],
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

fn keys(count: usize, value: f64) -> LottieTrack<f64> {
    LottieTrack::Keyframes(
        (0..count)
            .map(|frame| LottieKey {
                frame: frame as f64,
                value,
                easing: LottieEase::Hold,
            })
            .collect(),
    )
}

#[test]
fn opaque_legacy_state_is_omitted_and_only_extended_tracks_request_new_format() {
    let mut art = artwork();
    art.validate().unwrap();
    let legacy = serde_json::to_value(&art).unwrap();
    assert!(legacy["layers"][0].get("opacity").is_none());
    let loaded: LottieArtwork = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(loaded, art);
    assert!(!loaded.uses_layer_opacity());
    assert_eq!(serde_json::to_value(loaded).unwrap(), legacy);

    for opacity in [
        LottieTrack::Static(0.0),
        LottieTrack::Static(50.0),
        keys(2, 100.0),
    ] {
        art.layers[0].opacity = opacity;
        assert!(art.uses_layer_opacity());
        let saved = serde_json::to_value(&art).unwrap();
        assert!(saved["layers"][0].get("opacity").is_some());
        let loaded: LottieArtwork = serde_json::from_value(saved).unwrap();
        assert_eq!(loaded, art);
        loaded.validate().unwrap();
    }
}

#[test]
fn opacity_reuses_hold_linear_and_cubic_temporal_sampling() {
    let mut art = artwork();
    art.layers[0].opacity = LottieTrack::Keyframes(vec![
        LottieKey {
            frame: 0.0,
            value: 0.0,
            easing: LottieEase::Hold,
        },
        LottieKey {
            frame: 10.0,
            value: 25.0,
            easing: LottieEase::Linear,
        },
        LottieKey {
            frame: 20.0,
            value: 75.0,
            // Linear x(t), y(t)=t^3: halfway through time is 1/8 of the change.
            easing: LottieEase::Cubic {
                out: [1.0 / 3.0, 0.0],
                input: [2.0 / 3.0, 0.0],
            },
        },
        LottieKey {
            frame: 30.0,
            value: 100.0,
            easing: LottieEase::Linear,
        },
    ]);
    art.validate().unwrap();
    for (frame, expected) in [
        (-5.0, 0.0),
        (9.0, 0.0),
        (10.0, 0.25),
        (15.0, 0.5),
        (20.0, 0.75),
        (25.0, 0.78125),
        (30.0, 1.0),
        (99.0, 1.0),
    ] {
        assert!((art.layers[0].opacity_at(frame).unwrap() - expected).abs() < 1e-9);
    }
}

#[test]
fn invalid_opacity_and_combined_transform_opacity_key_budgets_are_refused() {
    let mut art = artwork();
    for value in [-0.01, 100.01, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        art.layers[0].opacity = LottieTrack::Static(value);
        assert!(art.validate().is_err());
        assert!(art.layers[0].opacity_at(0.0).is_none());
        art.layers[0].opacity = keys(2, value);
        assert!(art.validate().is_err());
    }
    art.layers[0].opacity = keys(MAX_LOTTIE_KEYS, 50.0);
    art.validate().unwrap();
    art.layers[0].transform.rotation = keys(1, 0.0);
    assert!(
        art.validate().is_err(),
        "opacity shares the transform budget"
    );
    art.layers[0].transform.rotation = LottieTrack::Static(0.0);
    let mut extra = art.layers[0].clone();
    extra.opacity = keys(1, 100.0);
    art.layers.push(extra);
    assert!(
        art.validate().is_err(),
        "opacity shares the budget across layers"
    );
}
