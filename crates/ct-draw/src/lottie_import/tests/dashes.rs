use super::*;

fn with_dash(entries: Value) -> Value {
    let mut value = fixture();
    value["layers"][0]["shapes"][1] =
        json!({"ty":"st","c":{"a":0,"k":[1,0,0]},"w":{"a":0,"k":2},"lc":1,"d":entries});
    value
}

#[test]
fn static_dash_gap_order_odd_repetition_and_signed_offset_preserve_existing_stroke_state() {
    let value = with_dash(json!([
        {"n":"d","nm":"dash","v":{"a":0,"k":4}},
        {"n":"g","v":{"a":0,"k":[2]}},
        {"n":"d","v":{"k":1}},
        {"n":"o","v":{"a":0,"k":-1}}
    ]));
    let art = parse(&value).unwrap();
    let stroke = art.layers[0].shapes[0].stroke.unwrap();
    let dash = stroke.dash.unwrap();
    assert!(art.uses_dashes());
    assert_eq!(dash.lengths(), &[4.0, 2.0, 1.0]);
    assert_eq!(dash.normalized_count(), 6);
    assert_eq!(dash.period(), 14.0);
    assert_eq!(dash.offset(), 13.0);
    assert_eq!(stroke.paint.original, [255, 0, 0, 255]);
    assert_eq!(stroke.paint.opacity, 1.0);
    assert_eq!(stroke.cap, SvgCap::Butt);
    let solid = parse(&fixture()).unwrap();
    assert!(!solid.uses_dashes());
    let mut value = with_dash(json!([{"n":"d","v":{"a":0,"k":4}}]));
    assert_eq!(
        parse(&value).unwrap().layers[0].shapes[0]
            .stroke
            .unwrap()
            .dash
            .unwrap()
            .period(),
        8.0
    );
    value["layers"][0]["shapes"][1]["d"] = Value::Array(
        (0..32)
            .map(|i| json!({"n":if i%2==0 {"d"} else {"g"},"v":{"a":0,"k":1}}))
            .collect(),
    );
    assert_eq!(
        parse(&value).unwrap().layers[0].shapes[0]
            .stroke
            .unwrap()
            .dash
            .unwrap()
            .lengths()
            .len(),
        32
    );
}

#[test]
fn imported_dashes_share_rgb_opacity_frame_grid_trim_speed_and_used_only29() {
    let mut value = with_dash(
        json!([{"n":"d","v":{"a":0,"k":8}},{"n":"g","v":{"a":0,"k":4}},{"n":"o","v":{"a":0,"k":2}}]),
    );
    value["w"] = json!(64);
    value["h"] = json!(24);
    value["fr"] = json!(10);
    value["op"] = json!(20);
    value["layers"][0]["op"] = json!(20);
    value["layers"][0]["ks"]["o"] = json!({"a":0,"k":50});
    value["layers"][0]["shapes"][0] = json!({"ty":"sh","ks":{"a":0,"k":{"v":[[4,12],[60,12]],"i":[[0,0],[0,0]],"o":[[0,0],[0,0]],"c":false}}});
    value["layers"][0]["shapes"][1]["o"] = json!({"a":0,"k":50});
    value["layers"][0]["shapes"][1]["c"] =
        json!({"a":1,"k":[{"t":0,"s":[1,0,0],"h":1},{"t":10,"s":[0,0,1]}]});
    let art = parse(&value).unwrap();
    let dash = art.layers[0].shapes[0].stroke.unwrap().dash;
    assert_eq!(art.layers[0].paint_tracks.len(), 1);
    assert_eq!(art.layers[0].shapes[0].stroke.unwrap().paint.opacity, 0.5);
    assert_eq!(art.layers[0].opacity_at(10.0), Some(0.5));
    let mut clip = ct_model::Clip::new(
        ct_model::Time::ZERO,
        ct_model::Time::from_millis(600),
        ct_model::ClipSource::Lottie(std::sync::Arc::new(art.clone())),
        ct_model::Time::from_millis(400),
        Some(art.duration()),
    );
    clip.speed = ct_model::Speed::from_ppm(2_000_000);
    let mut project = ct_model::Project::default();
    project.timeline.insert_clip(0, clip.clone()).unwrap();
    assert_eq!(project.required_version(), 29);
    for (at, frame, color) in [(100, 6, [64, 0, 0, 64]), (300, 10, [0, 0, 64, 64])] {
        let frame_at = art
            .frame_at(clip.source_time(ct_model::Time::from_millis(at)))
            .unwrap();
        assert_eq!(frame_at, frame);
        let raster = crate::svg::rasterize_lottie(&art, frame_at, [64, 24]).unwrap();
        assert_eq!(raster.pixel(6, 12), color);
        assert_eq!(raster.pixel(12, 12), [0; 4]);
    }
    let mut edited = art.clone();
    edited.layers[0].shapes[0]
        .stroke
        .as_mut()
        .unwrap()
        .paint
        .override_color = Some([0, 255, 0, 255]);
    assert_eq!(
        crate::svg::rasterize_lottie(&edited, 10, [64, 24])
            .unwrap()
            .pixel(6, 12),
        [0, 64, 0, 64]
    );
    assert_eq!(edited.layers[0].shapes[0].stroke.unwrap().dash, dash);
    edited.layers[0].shapes[0]
        .stroke
        .as_mut()
        .unwrap()
        .paint
        .override_color = None;
    assert_eq!(edited, art);
}

#[test]
fn malformed_animated_unknown_and_excessive_dash_work_refuse_instead_of_becoming_solid() {
    for entries in [
        json!([]),
        json!([{"n":"o","v":{"a":0,"k":0}}]),
        json!([{"n":"g","v":{"a":0,"k":1}}]),
        json!([{"n":"d","v":{"a":0,"k":1}},{"n":"d","v":{"a":0,"k":1}}]),
        json!([{"n":"d","v":{"a":0,"k":1}},{"n":"o","v":{"a":0,"k":0}},{"n":"g","v":{"a":0,"k":1}}]),
        json!([{"n":"d","v":{"a":0,"k":0}},{"n":"g","v":{"a":0,"k":0}}]),
        json!([{"n":"d","v":{"a":0,"k":-1}}]),
        json!([{"n":"d","v":{"a":0,"k":600000}}]),
        json!([{"n":"d","v":{"a":0,"k":1}},{"n":"o","v":{"a":0,"k":1000001}}]),
        json!([{"n":"d","v":{"a":1,"k":[{"t":0,"s":[1],"h":1},{"t":10,"s":[2]}]}}]),
        json!([{"n":"d","v":{"a":0,"k":1e100}}]),
        json!([{"n":"d","v":{"a":0,"k":1},"unknown":1}]),
        json!([{"n":"d","v":{"a":0,"k":1,"x":"expression"}}]),
        json!([{"n":"d"}]),
        json!([{"v":{"a":0,"k":1}}]),
        json!([{"n":"x","v":{"a":0,"k":1}}]),
    ] {
        assert!(parse(&with_dash(entries.clone())).is_err(), "{entries}");
    }
    let entries = Value::Array(
        (0..33)
            .map(|i| json!({"n":if i%2==0 {"d"} else {"g"},"v":{"a":0,"k":1}}))
            .collect(),
    );
    assert!(parse(&with_dash(entries)).is_err());
    let tiny =
        with_dash(json!([{"n":"d","v":{"a":0,"k":0.000001}},{"n":"g","v":{"a":0,"k":0.000001}}]));
    let mut reference = parse(&with_dash(json!([
        {"n":"d","v":{"a":0,"k":4}},
        {"n":"g","v":{"a":0,"k":4}}
    ])))
    .unwrap();
    reference.layers[0].shapes[0].stroke.as_mut().unwrap().dash =
        Some(ct_model::svg::SvgDash::new(&[0.000001, 0.000001], 0.0).unwrap());
    let svg = ct_model::svg::SvgArtwork {
        clip_rects: Vec::new(),
        name: "Literal excessive dash work".into(),
        viewport: reference.viewport,
        shapes: reference.layers[0].shapes.clone(),
        opacity_groups: Vec::new(),
        gradients: Vec::new(),
    };
    assert!(
        svg.validate()
            .unwrap_err()
            .to_string()
            .contains("dash work")
    );
    // Lottie deliberately wraps the shape validation failure before its later
    // aggregate-work check; do not change production diagnostics for this test.
    assert_eq!(
        parse(&tiny).unwrap_err(),
        "invalid embedded Lottie path or paint"
    );
    let mut square_dot =
        with_dash(json!([{"n":"d","v":{"a":0,"k":0}},{"n":"g","v":{"a":0,"k":8}}]));
    square_dot["layers"][0]["shapes"][1]["lc"] = json!(3);
    assert!(parse(&square_dot).is_err());
    square_dot["layers"][0]["shapes"][1]["lc"] = json!(2);
    assert!(parse(&square_dot).is_ok());
}
