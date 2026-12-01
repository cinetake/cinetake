use super::*;

fn polygon(kind: i64, points: i64, rotation: f64, direction: i64) -> Value {
    let mut geometry = json!({"ty":"sr","sy":kind,"d":direction,"pt":{"a":0,"k":points},"p":{"a":0,"k":[0,0]},"r":{"a":0,"k":rotation},"or":{"a":0,"k":10},"os":{"a":0,"k":0}});
    if kind == 1 {
        geometry["ir"] = json!({"a":0,"k":4});
        geometry["is"] = json!({"a":0,"k":0});
    }
    geometry
}

fn with_geometry(geometry: Value) -> Value {
    let mut value = fixture();
    value["layers"][0]["shapes"][0] = geometry;
    value
}

fn vertices(art: &LottieArtwork) -> Vec<[f64; 2]> {
    let path = &art.layers[0].shapes[0].path;
    assert!(matches!(path.first(), Some(SvgCommand::Move(_))));
    assert_eq!(path.last(), Some(&SvgCommand::Close));
    path[..path.len() - 1]
        .iter()
        .map(|command| match command {
            SvgCommand::Move(point) | SvgCommand::Line(point) => *point,
            _ => panic!("unrounded polystar contains curved geometry"),
        })
        .collect()
}

fn near(actual: &[[f64; 2]], expected: &[[f64; 2]]) {
    assert_eq!(actual.len(), expected.len());
    for (index, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        for (axis, (actual, expected)) in actual.iter().zip(expected).enumerate() {
            assert!(
                (actual - expected).abs() <= 1e-9,
                "vertex{index} axis{axis}: {actual} != {expected}"
            );
        }
    }
}

fn signed_area(vertices: &[[f64; 2]]) -> f64 {
    vertices
        .iter()
        .zip(vertices.iter().cycle().skip(1))
        .take(vertices.len())
        .map(|(a, b)| a[0] * b[1] - a[1] * b[0])
        .sum::<f64>()
        / 2.0
}

#[test]
fn unrounded_polygons_keep_literal_cardinal_vertices_clockwise_rotation_and_direction() {
    let clockwise = vertices(&parse(&with_geometry(polygon(2, 4, 0.0, 1))).unwrap());
    near(
        &clockwise,
        &[[0.0, -10.0], [10.0, 0.0], [0.0, 10.0], [-10.0, 0.0]],
    );
    assert!(signed_area(&clockwise) > 0.0);
    let reversed = vertices(&parse(&with_geometry(polygon(2, 4, 0.0, 3))).unwrap());
    near(
        &reversed,
        &[[0.0, -10.0], [-10.0, 0.0], [0.0, 10.0], [10.0, 0.0]],
    );
    assert!(signed_area(&reversed) < 0.0);
    // A rotated triangle distinguishes +r from the contradictory latest -r
    // pseudocode without taking expected values from the implementation.
    let rotated = vertices(&parse(&with_geometry(polygon(2, 3, 90.0, 1))).unwrap());
    near(
        &rotated,
        &[
            [10.0, 0.0],
            [-5.0, 8.660_254_037_844_386],
            [-5.0, -8.660_254_037_844_386],
        ],
    );
    let mut array_count = with_geometry(polygon(2, 4, 0.0, 1));
    array_count["layers"][0]["shapes"][0]["pt"]["k"] = json!([4]);
    near(&vertices(&parse(&array_count).unwrap()), &clockwise);
}

#[test]
fn static_stars_keep_independent_inner_radius_on_both_axes_and_shared_paint_dash_state() {
    let mut shape = polygon(1, 3, 90.0, 1);
    shape["p"] = json!({"a":0,"k":[2,3,0]});
    let mut value = with_geometry(shape);
    value["layers"][0]["shapes"].as_array_mut().unwrap().insert(1,json!({"ty":"st","c":{"a":0,"k":[0,0,1]},"o":{"a":0,"k":50},"w":{"a":0,"k":2},"lc":1,"d":[{"n":"d","v":{"a":0,"k":4}},{"n":"g","v":{"a":0,"k":2}}]}));
    value["layers"][0]["shapes"][2]["c"] =
        json!({"a":1,"k":[{"t":0,"s":[1,0,0],"h":1},{"t":30,"s":[0,1,0]}]});
    value["layers"][0]["ks"]["o"] = json!({"a":0,"k":50});
    let art = parse(&value).unwrap();
    near(
        &vertices(&art),
        &[
            [12.0, 3.0],
            [4.0, 6.464_101_615_137_754],
            [-3.0, 11.660_254_037_844_386],
            [-2.0, 3.0],
            [-3.0, -5.660_254_037_844_386],
            [4.0, -0.464_101_615_137_754_4],
        ],
    );
    assert_eq!(art.layers[0].paint_tracks.len(), 1);
    assert_eq!(art.layers[0].opacity_at(15.0), Some(0.5));
    let stroke = art.layers[0].shapes[0].stroke.unwrap();
    assert_eq!(stroke.paint.opacity, 0.5);
    assert_eq!(stroke.dash.unwrap().lengths(), &[4.0, 2.0]);
    let mut project = ct_model::Project::default();
    project
        .timeline
        .insert_clip(
            0,
            ct_model::Clip::new(
                ct_model::Time::ZERO,
                art.duration(),
                ct_model::ClipSource::Lottie(std::sync::Arc::new(art.clone())),
                ct_model::Time::ZERO,
                Some(art.duration()),
            ),
        )
        .unwrap();
    assert_eq!(project.required_version(), 29);
    let mut zero_inner = polygon(1, 4, 0.0, 1);
    zero_inner["ir"] = json!({"a":0,"k":0});
    let literal = vertices(&parse(&with_geometry(zero_inner.clone())).unwrap());
    assert_eq!(literal.len(), 8);
    assert!(
        literal
            .iter()
            .skip(1)
            .step_by(2)
            .all(|point| *point == [0.0, 0.0])
    );
    zero_inner["or"] = json!({"a":0,"k":0});
    assert!(parse(&with_geometry(zero_inner)).is_err());
}

#[test]
fn polystar_static_integer_numeric_enums_and_existing_path_budgets_refuse_unsupported_inputs() {
    let base = polygon(1, 5, 0.0, 1);
    for (key, value) in [
        ("pt", json!({"a":0,"k":2})),
        ("pt", json!({"a":0,"k":128.1})),
        ("pt", json!({"a":0,"k":3.5})),
        (
            "pt",
            json!({"a":1,"k":[{"t":0,"s":[3],"h":1},{"t":1,"s":[4]}]}),
        ),
        ("d", json!(2)),
        ("d", json!(0)),
        ("sy", json!(3)),
        ("sy", json!(0)),
        (
            "r",
            json!({"a":1,"k":[{"t":0,"s":[0],"h":1},{"t":1,"s":[10]}]}),
        ),
        ("p", json!({"a":0,"k":[0,0,1]})),
        (
            "p",
            json!({"a":1,"k":[{"t":0,"s":[0,0],"h":1},{"t":1,"s":[1,1]}]}),
        ),
        ("or", json!({"a":0,"k":-1})),
        ("ir", json!({"a":0,"k":-1})),
        ("or", json!({"a":0,"k":1e100})),
        ("p", json!({"a":0,"k":[1000000,0]})),
        ("os", json!({"a":0,"k":0.01})),
        ("is", json!({"a":0,"k":-1})),
        (
            "os",
            json!({"a":1,"k":[{"t":0,"s":[0],"h":1},{"t":1,"s":[0]}]}),
        ),
        ("unknown", json!(1)),
    ] {
        let mut shape = base.clone();
        shape[key] = value;
        assert!(parse(&with_geometry(shape)).is_err(), "{key}");
    }
    for key in ["d", "sy", "pt", "p", "r", "or", "ir"] {
        let mut shape = base.clone();
        shape.as_object_mut().unwrap().remove(key);
        assert!(parse(&with_geometry(shape)).is_err(), "missing{key}");
    }
    let maximum = parse(&with_geometry(polygon(1, 128, 0.0, 1))).unwrap();
    assert_eq!(maximum.layers[0].shapes[0].path.len(), 257);
    let mut excessive = fixture();
    let group = json!({"ty":"gr","it":[polygon(1,128,0.0,1),{"ty":"fl","c":{"a":0,"k":[1,0,0]},"o":{"a":0,"k":100}}]});
    excessive["layers"][0]["shapes"] = Value::Array(vec![group; 40]);
    assert!(parse(&excessive).unwrap_err().contains("shape/path limits"));
    let source = serde_json::to_string(&with_geometry(polygon(2, 4, 0.0, 1))).unwrap();
    let marker = r#""pt":{"a":0,"k":4}"#;
    assert_eq!(source.matches(marker).count(), 1);
    for count in ["4.0", "4e0", "3.000000000000000001", "3e-10000"] {
        let invalid = source.replacen(marker, &format!("\"pt\":{{\"a\":0,\"k\":{count}}}"), 1);
        assert!(
            parse_lottie("Exact point-count refusal", invalid.as_bytes()).is_err(),
            "{count}"
        );
    }
}
