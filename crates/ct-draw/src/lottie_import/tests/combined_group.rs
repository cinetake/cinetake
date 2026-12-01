use super::*;

#[test]
fn formerly_refused_same_group_static_and_animated_opacity_motion_keep_exact_profiles() {
    // Exact former group_motion negative cases2/4, before deliberate domain migration.
    let mut former = super::group_motion::grouped();
    former["layers"][0]["shapes"][0]["it"][1]["o"] = json!({"a":0,"k":50});
    let art = parse(&former).unwrap();
    assert!(art.uses_group_motion());
    assert!(!art.uses_animated_group_opacity());
    assert_eq!(art.layers[0].opacity_groups[0].opacity_at(15.0), Some(0.5));
    assert_eq!(
        (
            art.layers[0].opacity_groups[0].first_shape,
            art.layers[0].opacity_groups[0].end_shape
        ),
        (1, 2)
    );
    former["layers"][0]["shapes"][0]["it"][1]["o"] =
        json!({"a":1,"k":[{"t":0,"s":[100],"h":1},{"t":30,"s":[100]}]});
    let art = parse(&former).unwrap();
    assert!(art.uses_combined_group_animation());
    assert_eq!(art.layers[0].opacity_groups[0].opacity_at(15.0), Some(1.0));
    // Exact former animated_group_opacity negative case4: same group's position keys.
    let mut former = super::animated_group_opacity::direct();
    former["layers"][0]["shapes"][0]["it"][2]["p"] =
        json!({"a":1,"k":[{"t":0,"s":[0,0],"h":1},{"t":30,"s":[1,0]}]});
    let art = parse(&former).unwrap();
    assert!(art.uses_combined_group_animation());
    let layer = &art.layers[0];
    assert_eq!(
        (
            layer.transform_groups[0].first_shape,
            layer.transform_groups[0].end_shape
        ),
        (0, 1)
    );
    assert_eq!(layer.opacity_groups[0].opacity_at(15.0), Some(1.0));
    assert_eq!(
        layer.transform_groups[0].transform.matrix_at(15.0).unwrap(),
        IDENTITY
    );
    // A nonopaque descendant still refuses, including inside the moving group.
    let outer = former["layers"][0]["shapes"][0]["it"][2].clone();
    let mut nested = fixture()["layers"][0]["shapes"].as_array().unwrap().clone();
    nested.push(json!({"ty":"tr","o":{"a":0,"k":50}}));
    former["layers"][0]["shapes"][0]["it"] = json!([{"ty":"gr","it":nested},outer]);
    assert!(parse(&former).is_err());
}
