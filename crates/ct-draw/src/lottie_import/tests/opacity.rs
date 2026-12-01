use super::*;

fn animated(from: f64, to: f64) -> Value {
    json!({"a":1,"k":[
        {"t":0,"s":[from],"e":[to],"o":{"x":[0.25],"y":[0.25]},"i":{"x":[0.75],"y":[0.75]}},
        {"t":30}
    ]})
}

#[test]
fn static_and_animated_layer_opacity_preserve_authored_tracks() {
    let mut v = fixture();
    v["layers"][0]["ks"].as_object_mut().unwrap().remove("o");
    assert!(!parse(&v).unwrap().uses_layer_opacity());
    for value in [0.0, 37.5, 100.0] {
        v["layers"][0]["ks"]["o"] = json!({"a":0,"k":value});
        let a = parse(&v).unwrap();
        assert_eq!(a.layers[0].opacity, LottieTrack::Static(value));
        assert_eq!(a.layers[0].opacity_at(15.0), Some(value / 100.0));
    }
    v["layers"][0]["ks"]["o"] = animated(0.0, 100.0);
    let a = parse(&v).unwrap();
    let LottieTrack::Keyframes(keys) = &a.layers[0].opacity else {
        panic!("authored keys")
    };
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[1].value, 100.0, "terminal value comes from previous e");
    assert_eq!(keys[0].easing, LottieEase::Linear);
    assert_eq!(a.layers[0].opacity_at(15.0), Some(0.5));

    v["layers"][0]["ks"]["o"]["k"][0]["o"] = json!({"x":1.0/3.0,"y":0});
    v["layers"][0]["ks"]["o"]["k"][0]["i"] = json!({"x":2.0/3.0,"y":0});
    let a = parse(&v).unwrap();
    assert!((a.layers[0].opacity_at(15.0).unwrap() - 0.125).abs() < 1e-9);
    v["layers"][0]["ks"]["o"] = json!({"a":1,"k":[{"t":0,"s":[20],"h":1},{"t":30,"s":[80]}]});
    let a = parse(&v).unwrap();
    assert_eq!(a.layers[0].opacity_at(29.0), Some(0.2));
    assert_eq!(a.layers[0].opacity_at(30.0), Some(0.8));
}

#[test]
fn invalid_layer_opacity_and_nonopaque_or_animated_groups_still_refuse() {
    for value in [-1.0, 100.01] {
        let mut v = fixture();
        v["layers"][0]["ks"]["o"] = json!({"a":0,"k":value});
        assert!(parse(&v).is_err());
        v["layers"][0]["ks"]["o"] = animated(0.0, value);
        assert!(parse(&v).is_err());
    }
    let mut v = fixture();
    v["layers"][0]["ks"]["o"] = animated(0.0, 100.0);
    v["layers"][0]["ks"]["o"]["k"][1]["s"] = json!([50]);
    assert!(
        parse(&v).is_err(),
        "conflicting end/next start remains unsupported"
    );
    v["layers"][0]["ks"]["o"]["k"][1]["s"] = json!([100]);
    v["layers"][0]["ks"]["o"]["k"][1]["t"] = json!(0);
    assert!(parse(&v).is_err(), "duplicate key time remains invalid");

    for opacity in [json!({"a":0,"k":50}), animated(100.0, 100.01)] {
        let mut v = fixture();
        let mut items = v["layers"][0]["shapes"].as_array().unwrap().clone();
        if opacity.get("a").and_then(Value::as_i64) == Some(0) {
            // Flat static50% is now admitted and checked positively by the new
            // group-opacity case. Preserve this negative assertion for the
            // explicitly unsupported nested-nonopaque contract instead.
            let mut inner = items.clone();
            inner.push(json!({"ty":"tr","o":{"a":0,"k":50}}));
            items = vec![json!({"ty":"gr","it":inner}), json!({"ty":"gr","it":items})];
        }
        items.push(json!({"ty":"tr","o":opacity}));
        v["layers"][0]["shapes"] = json!([{"ty":"gr","it":items}]);
        assert!(parse(&v).is_err());
        v["layers"][0]["shapes"][0]["it"][2]["o"] = json!({"a":0,"k":100});
        assert!(parse(&v).is_ok(), "ordinary opaque group remains supported");
    }
}

#[test]
fn layer_opacity_uses_the_same_import_key_budget_as_transforms() {
    let mut v = fixture();
    let keys = |count: usize| {
        (0..count)
            .map(|frame| json!({"t":frame,"s":[50],"h":1}))
            .collect::<Vec<_>>()
    };
    v["layers"][0]["ks"]["r"] = animated(0.0, 90.0);
    v["layers"][0]["ks"]["o"] = json!({"a":1,"k":keys(MAX_LOTTIE_KEYS - 2)});
    assert!(parse(&v).is_ok());
    v["layers"][0]["ks"]["o"] = json!({"a":1,"k":keys(MAX_LOTTIE_KEYS - 1)});
    assert!(parse(&v).is_err());
}
