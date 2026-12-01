use super::*;

fn animated(value: f64) -> Value {
    json!({"a":1,"k":[{"t":0,"s":[100.0],"e":[value],"o":{"x":[0.25],"y":[0.25]},"i":{"x":[0.75],"y":[0.75]}},{"t":30}]})
}
pub(super) fn direct() -> Value {
    let mut v = fixture();
    let mut items = v["layers"][0]["shapes"].as_array().unwrap().clone();
    items.push(json!({"ty":"tr","o":animated(100.0)}));
    v["layers"][0]["shapes"] = json!([{"ty":"gr","it":items}]);
    v
}

#[test]
fn formerly_refused_direct_group_opacity_now_preserves_exact_keys_and_narrow_domain() {
    // Exact prior animated(100,100) negative-loop input; baseline source is archived.
    let v = direct();
    let art = parse(&v).unwrap();
    let group = &art.layers[0].opacity_groups[0];
    assert_eq!(
        (group.first_shape, group.end_shape, group.opacity),
        (0, 1, 100.0)
    );
    assert!(matches!(
        group.opacity_track,
        Some(LottieTrack::Keyframes(_))
    ));
    for frame in [0.0, 15.0, 30.0] {
        assert_eq!(group.opacity_at(frame), Some(1.0));
    }
    let mut cubic = v.clone();
    cubic["layers"][0]["shapes"][0]["it"][2]["o"] = json!({"a":1,"k":[{"t":0,"s":[0],"e":[100],"o":{"x":1.0/3.0,"y":0},"i":{"x":2.0/3.0,"y":0}},{"t":30}]});
    let parsed = parse(&cubic).unwrap();
    assert!((parsed.layers[0].opacity_groups[0].opacity_at(15.0).unwrap() - 0.125).abs() < 1e-9);
    for invalid in 0..6 {
        let mut bad = v.clone();
        match invalid {
            0 => bad["layers"][0]["shapes"][0]["it"][2]["o"] = animated(100.01),
            1 => {
                let child = bad["layers"][0]["shapes"][0].clone();
                bad["layers"][0]["shapes"] = json!([{"ty":"gr","it":[child]}]);
            }
            2 => {
                let child = bad["layers"][0]["shapes"][0].clone();
                bad["layers"][0]["shapes"]
                    .as_array_mut()
                    .unwrap()
                    .push(child.clone());
                let pair = parse(&bad).unwrap();
                assert!(pair.uses_sibling_group_animation());
                assert_eq!(pair.layers[0].opacity_groups.len(), 2);
                bad["layers"][0]["shapes"]
                    .as_array_mut()
                    .unwrap()
                    .push(child);
            }
            3 => {
                let mut leaf = fixture()["layers"][0]["shapes"].as_array().unwrap().clone();
                leaf.push(json!({"ty":"tr","o":{"a":0,"k":50}}));
                let opacity = bad["layers"][0]["shapes"][0]["it"][2].clone();
                bad["layers"][0]["shapes"][0]["it"] = json!([{"ty":"gr","it":leaf},opacity]);
            }
            4 => {
                let mut sibling = fixture()["layers"][0]["shapes"].as_array().unwrap().clone();
                sibling.push(
                    json!({"ty":"tr","p":{"a":1,"k":[{"t":0,"s":[0,0],"h":1},{"t":30,"s":[1,0]}]}}),
                );
                bad["layers"][0]["shapes"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"ty":"gr","it":sibling}));
                let pair = parse(&bad).unwrap();
                assert!(pair.uses_sibling_group_animation());
                assert!(!pair.uses_combined_group_animation());
                let third = bad["layers"][0]["shapes"][0].clone();
                bad["layers"][0]["shapes"]
                    .as_array_mut()
                    .unwrap()
                    .push(third);
            }
            _ => bad["layers"][0]["shapes"][0]["it"][2]["o"]["k"][1]["e"] = json!([-1]),
        }
        assert!(parse(&bad).is_err(), "case{invalid}");
    }
    let mut budget = v;
    budget["layers"][0]["ks"]["r"] = json!({"a":1,"k":[{"t":0,"s":[0],"h":1},{"t":30,"s":[90]}]});
    let keys = |count| {
        (0..count)
            .map(|frame| json!({"t":frame,"s":[50],"h":1}))
            .collect::<Vec<_>>()
    };
    budget["layers"][0]["shapes"][0]["it"][2]["o"] = json!({"a":1,"k":keys(MAX_LOTTIE_KEYS-2)});
    assert!(parse(&budget).is_ok());
    budget["layers"][0]["shapes"][0]["it"][2]["o"] = json!({"a":1,"k":keys(MAX_LOTTIE_KEYS-1)});
    assert!(parse(&budget).is_err());
}
