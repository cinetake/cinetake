use super::*;

fn moving() -> Value {
    json!({"ty":"tr","a":{"a":0,"k":[1,1]},"p":{"a":1,"k":[{"t":0,"s":[18,4],"o":{"x":0,"y":0},"i":{"x":1,"y":1}},{"t":30,"s":[20,5]}]},"s":{"a":1,"k":[{"t":0,"s":[100,100],"h":1},{"t":30,"s":[200,100]}]},"r":{"a":1,"k":[{"t":0,"s":[0],"o":{"x":0.25,"y":0},"i":{"x":0.75,"y":1}},{"t":30,"s":[90]}]},"o":{"a":0,"k":100}})
}
pub(super) fn grouped() -> Value {
    let mut v = fixture();
    let leaf = v["layers"][0]["shapes"].clone();
    v["layers"][0]["shapes"] =
        json!([{"ty":"gr","it":[{"ty":"gr","it":leaf.clone()},moving()]},{"ty":"gr","it":leaf}]);
    v
}

#[test]
fn direct_group_motion_keeps_one_range_independent_static_descendants_and_keys() {
    let v = grouped();
    let art = parse(&v).unwrap();
    let layer = &art.layers[0];
    assert_eq!(layer.shapes.len(), 2);
    assert_eq!(layer.transform_groups.len(), 1);
    let group = &layer.transform_groups[0];
    assert_eq!((group.first_shape, group.end_shape), (1, 2));
    assert_eq!(layer.shapes[0].transform, IDENTITY);
    assert_eq!(layer.shapes[1].transform, IDENTITY);
    assert_eq!(group.transform.anchor, [1.0, 1.0]);
    let LottieTrack::Keyframes(keys) = &group.transform.rotation else {
        panic!()
    };
    assert!(matches!(keys[0].easing, LottieEase::Cubic { .. }));
    let LottieTrack::Keyframes(keys) = &group.transform.scale else {
        panic!()
    };
    assert_eq!(keys[0].easing, LottieEase::Hold);
    let mut static_value = v;
    let tr = &mut static_value["layers"][0]["shapes"][0]["it"][1];
    tr["p"] = json!({"a":0,"k":[18,4]});
    tr["s"] = json!({"a":0,"k":[100,100]});
    tr["r"] = json!({"a":0,"k":0});
    let static_art = parse(&static_value).unwrap();
    assert!(!static_art.uses_group_motion());
    assert!(
        serde_json::to_value(&static_art).unwrap()["layers"][0]
            .get("transform_groups")
            .is_none()
    );
    assert_eq!(
        static_art.layers[0].shapes[1].transform,
        [1.0, 0.0, 0.0, 1.0, 17.0, 3.0]
    );
}

#[test]
fn nested_multiple_nonopaque_root_and_unrepresentable_group_profiles_refuse() {
    for invalid in 0..9 {
        let mut v = grouped();
        match invalid {
            0 => {
                let child = v["layers"][0]["shapes"][0].clone();
                v["layers"][0]["shapes"] = json!([{"ty":"gr","it":[child]}]);
            }
            1 => {
                let child = v["layers"][0]["shapes"][0].clone();
                v["layers"][0]["shapes"][1] = child.clone();
                // The exact former refusal is the new two-sibling input.
                let pair = parse(&v).unwrap();
                assert!(pair.uses_sibling_group_animation());
                assert_eq!(pair.layers[0].transform_groups.len(), 2);
                v["layers"][0]["shapes"].as_array_mut().unwrap().push(child);
            }
            2 => v["layers"][0]["shapes"][0]["it"][1]["o"] = json!({"a":0,"k":100.01}),
            3 => v["layers"][0]["shapes"]
                .as_array_mut()
                .unwrap()
                .push(json!({"ty":"tr","p":{"a":0,"k":[0,0]}})),
            4 => {
                v["layers"][0]["shapes"][0]["it"][1]["o"] =
                    json!({"a":1,"k":[{"t":0,"s":[100],"h":1},{"t":30,"s":[100.01]}]})
            }
            5 => {
                v["layers"][0]["shapes"][0]["it"][1]["a"] =
                    json!({"a":1,"k":[{"t":0,"s":[0,0],"h":1},{"t":30,"s":[0,0]}]})
            }
            6 => v["layers"][0]["shapes"][0]["it"][1]["sk"] = json!({"a":0,"k":1}),
            7 => v["layers"][0]["shapes"][0]["it"][1]["p"]["k"][0]["s"] = json!([0, 0, 1]),
            _ => v["layers"][0]["shapes"][0]["it"][1]["s"]["k"][1]["s"] = json!([1601, 100]),
        }
        assert!(parse(&v).is_err(), "case{invalid}");
    }
}

#[test]
fn group_motion_and_existing_transform_paint_tracks_share_global_budget() {
    let mut v = grouped();
    let keys = |count| {
        (0..count)
            .map(|frame| json!({"t":frame,"s":[0,0],"h":1}))
            .collect::<Vec<_>>()
    };
    v["layers"][0]["shapes"][0]["it"][1]["p"] = json!({"a":1,"k":keys(MAX_LOTTIE_KEYS-4)});
    assert!(parse(&v).is_ok());
    v["layers"][0]["ks"]["o"] = json!({"a":1,"k":[{"t":0,"s":[100],"h":1},{"t":30,"s":[50]}]});
    assert!(parse(&v).is_err());
}
