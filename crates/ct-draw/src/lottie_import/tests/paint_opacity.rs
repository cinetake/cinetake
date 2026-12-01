use super::*;

fn animated() -> Value {
    json!({"a":1,"k":[{"t":0,"s":[0],"h":1},{"t":30,"s":[100]}]})
}

#[test]
fn former_unsupported_paint_opacity_input_now_keeps_exact_hold_samples() {
    // This is the unchanged formerly-unsupported valid opacity input. Its
    // negative slot in paints.rs now checks an out-of-domain value instead.
    let mut v = fixture();
    v["layers"][0]["shapes"][1]["c"] = json!({"a":1,"k":[
        {"t":0,"s":[1.0,0.0,0.0],"e":[0.0,1.0,0.0],"o":{"x":[0.25,0.25,0.25],"y":[0.25,0.25,0.25]},"i":{"x":[0.75,0.75,0.75],"y":[0.75,0.75,0.75]}},
        {"t":30}
    ]});
    v["layers"][0]["shapes"][1]["o"] = animated();
    let art = parse(&v).unwrap();
    assert!(art.uses_paint_opacity());
    assert_eq!(art.layers[0].paint_opacity_tracks.len(), 1);
    assert_eq!(art.layers[0].shapes[0].fill.unwrap().paint.opacity, 1.0);
    for (frame, expected) in [(0.0, 0.0), (15.0, 0.0), (29.0, 0.0), (30.0, 1.0)] {
        assert_eq!(
            art.layers[0].paint_at(0, false, frame).unwrap().opacity,
            expected
        );
    }
}

#[test]
fn fill_and_stroke_opacity_use_linear_cubic_terminal_and_correct_nested_slots() {
    let mut v = fixture();
    let mut shapes = v["layers"][0]["shapes"].clone();
    shapes[1]["o"] = json!({"a":1,"k":[{"t":0,"s":[0],"e":[100],"o":{"x":[0.25],"y":[0]},"i":{"x":[0.75],"y":[1]}},{"t":30}]});
    shapes.as_array_mut().unwrap().insert(1,json!({"ty":"st","c":{"a":0,"k":[0,0,1,1]},"w":{"a":0,"k":2},"o":{"a":1,"k":[{"t":0,"s":[100],"h":1},{"t":30,"s":[25]}]}}));
    v["layers"][0]["shapes"] = json!([{"ty":"gr","it":shapes.clone()},{"ty":"gr","it":shapes}]);
    let art = parse(&v).unwrap();
    let layer = &art.layers[0];
    assert!(
        matches!(&layer.paint_opacity_tracks[1].opacity, LottieTrack::Keyframes(keys) if matches!(keys[0].easing, LottieEase::Cubic { .. }))
    );
    assert_eq!(
        layer
            .paint_opacity_tracks
            .iter()
            .map(|p| (p.shape, p.stroke))
            .collect::<Vec<_>>(),
        vec![(0, true), (0, false), (1, true), (1, false)]
    );
    for shape in [0, 1] {
        assert!((layer.paint_at(shape, false, 15.0).unwrap().opacity - 0.5).abs() < 1e-6);
        assert_eq!(layer.paint_at(shape, false, 30.0).unwrap().opacity, 1.0);
        assert_eq!(layer.paint_at(shape, true, 29.0).unwrap().opacity, 1.0);
        assert_eq!(layer.paint_at(shape, true, 30.0).unwrap().opacity, 0.25);
    }
    let plain = parse(&fixture()).unwrap();
    assert!(!plain.uses_paint_opacity());
    let saved = serde_json::to_value(&plain).unwrap();
    assert!(saved["layers"][0].get("paint_opacity_tracks").is_none());
    let mut static_value = fixture();
    static_value["layers"][0]["shapes"][1]["o"] = json!({"a":0,"k":50});
    let art = parse(&static_value).unwrap();
    assert!(!art.uses_paint_opacity());
    assert_eq!(art.layers[0].shapes[0].fill.unwrap().paint.opacity, 0.5);
}

#[test]
fn invalid_opacity_semantics_and_combined_rgb_layer_budget_refuse() {
    for invalid in 0..7 {
        let mut v = fixture();
        v["layers"][0]["shapes"][1]["o"] = animated();
        let opacity = &mut v["layers"][0]["shapes"][1]["o"];
        match invalid {
            0 => opacity["k"][0]["s"] = json!([-0.1]),
            1 => opacity["k"][1]["s"] = json!([100.1]),
            2 => opacity["k"][1]["e"] = json!([-0.1]),
            3 => opacity["k"][0]["to"] = json!([0, 0]),
            4 => opacity["k"][1]["t"] = json!(0),
            5 => opacity["k"][0]["s"] = json!([0, 0]),
            _ => opacity["k"][0]["o"] = json!({"x":[0.1,0.2],"y":0}),
        }
        assert!(parse(&v).is_err(), "case {invalid}");
    }
    let mut v = fixture();
    v["layers"][0]["shapes"][1]["c"] =
        json!({"a":1,"k":[{"t":0,"s":[1,0,0],"h":1},{"t":30,"s":[0,1,0]}]});
    v["layers"][0]["ks"]["o"] = json!({"a":1,"k":[{"t":0,"s":[100],"h":1},{"t":30,"s":[50]}]});
    let keys = |count| {
        (0..count)
            .map(|frame| json!({"t":frame,"s":[50],"h":1}))
            .collect::<Vec<_>>()
    };
    v["layers"][0]["shapes"][1]["o"] = json!({"a":1,"k":keys(MAX_LOTTIE_KEYS-4)});
    assert!(parse(&v).is_ok());
    v["layers"][0]["shapes"][1]["o"] = json!({"a":1,"k":keys(MAX_LOTTIE_KEYS-3)});
    assert!(parse(&v).is_err());
}
