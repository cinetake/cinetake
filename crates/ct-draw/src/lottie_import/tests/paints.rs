use super::*;

fn animated(from: [f64; 3], to: [f64; 3]) -> Value {
    json!({"a":1,"k":[
        {"t":0,"s":from,"e":to,"o":{"x":[0.25,0.25,0.25],"y":[0.25,0.25,0.25]},"i":{"x":[0.75,0.75,0.75],"y":[0.75,0.75,0.75]}},
        {"t":30}
    ]})
}

#[test]
fn animated_fill_and_stroke_keep_rgb_tracks_static_opacity_and_terminal_values() {
    let mut v = fixture();
    assert!(!parse(&v).unwrap().uses_paint_animation());
    v["layers"][0]["shapes"][1]["c"] = animated([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    v["layers"][0]["shapes"][1]["o"] = json!({"a":0,"k":50});
    v["layers"][0]["shapes"].as_array_mut().unwrap().insert(1, json!({"ty":"st","c":{"a":1,"k":[{"t":0,"s":[0,0,1,1],"h":1},{"t":30,"s":[1,1,0,1]}]},"w":{"a":0,"k":2},"o":{"a":0,"k":100}}));
    let art = parse(&v).unwrap();
    let layer = &art.layers[0];
    assert_eq!(layer.paint_tracks.len(), 2);
    assert_eq!(
        layer.paint_at(0, false, 15.0).unwrap().color(),
        [128, 128, 0, 255]
    );
    assert_eq!(layer.paint_at(0, false, 15.0).unwrap().opacity, 0.5);
    assert_eq!(
        layer.paint_at(0, true, 29.0).unwrap().color(),
        [0, 0, 255, 255]
    );
    assert_eq!(
        layer.paint_at(0, true, 30.0).unwrap().color(),
        [255, 255, 0, 255]
    );
    assert!(matches!(
        layer.paint_tracks[1].color,
        LottieTrack::Keyframes(_)
    ));
}

#[test]
fn nested_paint_slots_follow_render_order_and_share_the_import_budget() {
    let mut v = fixture();
    let mut front = v["layers"][0]["shapes"].clone();
    let mut back = front.clone();
    front[1]["c"] = animated([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    back[1]["c"] = animated([0.0, 0.0, 1.0], [1.0, 1.0, 0.0]);
    v["layers"][0]["shapes"] = json!([{"ty":"gr","it":front},{"ty":"gr","it":back}]);
    let art = parse(&v).unwrap();
    assert_eq!(
        art.layers[0]
            .paint_tracks
            .iter()
            .map(|p| (p.shape, p.stroke))
            .collect::<Vec<_>>(),
        vec![(0, false), (1, false)]
    );
    assert_eq!(
        art.layers[0].paint_at(0, false, 0.0).unwrap().color(),
        [0, 0, 255, 255]
    );
    assert_eq!(
        art.layers[0].paint_at(1, false, 0.0).unwrap().color(),
        [255, 0, 0, 255]
    );
    let mut v = fixture();
    v["layers"][0]["ks"]["r"] = json!({"a":1,"k":[{"t":0,"s":[0],"h":1},{"t":30,"s":[90]}]});
    let keys = |count| {
        (0..count)
            .map(|frame| json!({"t":frame,"s":[1,0,0],"h":1}))
            .collect::<Vec<_>>()
    };
    v["layers"][0]["shapes"][1]["c"] = json!({"a":1,"k":keys(MAX_LOTTIE_KEYS-2)});
    assert!(parse(&v).is_ok());
    v["layers"][0]["shapes"][1]["c"] = json!({"a":1,"k":keys(MAX_LOTTIE_KEYS-1)});
    assert!(parse(&v).is_err());
}

#[test]
fn invalid_or_unrepresented_color_semantics_refuse_instead_of_flattening() {
    let mut base = fixture();
    base["layers"][0]["shapes"][1]["c"] = animated([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    for invalid in 0..6 {
        let mut v = base.clone();
        let color = &mut v["layers"][0]["shapes"][1]["c"];
        match invalid {
            0 => color["k"][0]["s"] = json!([1, 0, 0, 0.5]),
            1 => color["k"][0]["s"] = json!([1.01, 0, 0]),
            2 => color["k"][1]["e"] = json!([0, -0.1, 0]),
            3 => color["k"][0]["o"]["x"] = json!([0.1, 0.2, 0.1]),
            4 => color["k"][0]["to"] = json!([0, 0, 0]),
            _ => {
                v["layers"][0]["shapes"][1]["o"] =
                    json!({"a":1,"k":[{"t":0,"s":[0],"h":1},{"t":30,"s":[100.1]}]})
            }
        }
        assert!(parse(&v).is_err(), "case {invalid}");
    }
}
