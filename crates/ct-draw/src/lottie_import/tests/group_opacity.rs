use super::*;
use ct_model::{Clip, ClipSource, Project, Time};
use std::sync::Arc;

fn wrap(items: Vec<Value>, opacity: Value) -> Value {
    let mut items = items;
    items.push(json!({"ty":"tr","o":opacity}));
    json!({"ty":"gr","it":items})
}

#[test]
fn former_flat50_refusal_fixture_now_preserves_one_group_and_literal_composite() {
    // Exact former flat static50 fixture from the old opacity-refusal loop.
    // This is an authorized admission expansion, not a baseline defect repair.
    let mut v = fixture();
    let items = v["layers"][0]["shapes"].as_array().unwrap().clone();
    v["layers"][0]["shapes"] = json!([wrap(items, json!({"a":0,"k":50}))]);
    let art = parse(&v).unwrap();
    assert_eq!(
        art.layers[0].opacity_groups,
        vec![LottieOpacityGroup {
            first_shape: 0,
            end_shape: 1,
            opacity: 50.0,
            opacity_track: None,
        }]
    );
    assert_eq!(
        crate::svg::rasterize_lottie(&art, 0, art.viewport)
            .unwrap()
            .pixel(16, 12),
        [128, 0, 0, 128]
    );
    let duration = art.duration();
    let mut p = Project::default();
    p.timeline
        .insert_clip(
            0,
            Clip::new(
                Time::ZERO,
                duration,
                ClipSource::Lottie(Arc::new(art)),
                Time::ZERO,
                Some(duration),
            ),
        )
        .unwrap();
    assert_eq!(p.required_version(), 28);
    assert_eq!(
        Project::from_json(&p.to_json(None).unwrap(), None).unwrap(),
        p
    );
}

#[test]
fn disjoint_ranges_follow_flattened_order_and_opaque_nesting_keeps_legacy_bytes() {
    let mut v = fixture();
    let items = v["layers"][0]["shapes"].as_array().unwrap().clone();
    let opaque = wrap(items.clone(), json!({"a":0,"k":100}));
    v["layers"][0]["shapes"] = json!([opaque.clone()]);
    let legacy = parse(&v).unwrap();
    assert!(!legacy.uses_group_opacity());
    assert!(
        serde_json::to_value(&legacy).unwrap()["layers"][0]
            .get("opacity_groups")
            .is_none()
    );
    v["layers"][0]["shapes"] = json!([
        wrap(vec![opaque.clone(), opaque], json!({"a":0,"k":50})),
        wrap(items.clone(), json!({"a":0,"k":0}))
    ]);
    let art = parse(&v).unwrap();
    assert_eq!(art.layers[0].shapes.len(), 3);
    assert_eq!(
        art.layers[0].opacity_groups,
        vec![
            LottieOpacityGroup {
                first_shape: 0,
                end_shape: 1,
                opacity: 0.0,
                opacity_track: None,
            },
            LottieOpacityGroup {
                first_shape: 1,
                end_shape: 3,
                opacity: 50.0,
                opacity_track: None,
            }
        ]
    );
    // The exact former held50->50 refusal is now an admitted direct-group track.
    v["layers"][0]["shapes"] = json!([wrap(
        items.clone(),
        json!({"a":1,"k":[{"t":0,"s":[50],"h":1},{"t":30,"s":[50]}]})
    )]);
    let formerly_refused = parse(&v).unwrap();
    assert_eq!(formerly_refused.layers[0].shapes.len(), 1);
    let group = &formerly_refused.layers[0].opacity_groups[0];
    assert!(group.opacity_track.is_some());
    for frame in [0.0, 15.0, 30.0] {
        assert_eq!(group.opacity_at(frame), Some(0.5));
    }
    for opacity in [
        json!({"a":0,"k":-1}),
        json!({"a":0,"k":101}),
        json!({"a":1,"k":[{"t":0,"s":[50],"h":1},{"t":30,"s":[101]}]}),
    ] {
        v["layers"][0]["shapes"] = json!([wrap(items.clone(), opacity)]);
        assert!(parse(&v).is_err());
    }
    v["layers"][0]["shapes"] = json!([wrap(
        vec![wrap(items, json!({"a":0,"k":50}))],
        json!({"a":0,"k":0})
    )]);
    assert!(
        parse(&v).is_err(),
        "zero-opacity parents still validate and refuse nested nonopaque content"
    );
}
