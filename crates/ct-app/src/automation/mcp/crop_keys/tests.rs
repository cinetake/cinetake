use super::*;
use crate::automation::protocol::*;

#[test]
fn crop_keys_strict_wire_required_four_nullable_edges_raw_cap_and_closed_additive_schema() {
    let wire = json!({"edit":"upsert_clip_crop_key","clip":"18446744073709551615","time":"0",
        "left_ppm":"950000","top_ppm":"0","right_ppm":"40000","bottom_ppm":"0"});
    let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(edit.clone()).unwrap(), wire);
    assert!(valid_crop_key_edit(&edit));
    for field in [
        "clip",
        "time",
        "left_ppm",
        "top_ppm",
        "right_ppm",
        "bottom_ppm",
    ] {
        let mut bad = wire.clone();
        bad.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Edit>(bad).is_err());
        let mut bad = wire.clone();
        bad[field] = json!(0);
        assert!(serde_json::from_value::<Edit>(bad).is_err());
        let mut bad = wire.clone();
        bad[field] = json!("01");
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for (field, value) in [
        ("clip", "0"),
        ("time", "-1"),
        ("left_ppm", "950001"),
        ("right_ppm", "40001"),
    ] {
        let mut bad = wire.clone();
        bad[field] = json!(value);
        let operation: Edit = serde_json::from_value(bad).unwrap();
        assert!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::EditBatch {
                    operations: vec![operation]
                }
            }
            .validate()
            .is_err()
        );
    }
    for tag in ["linear", "ease_in", "ease_out", "ease_in_out", "hold"] {
        let wire = json!({"edit":"set_clip_crop_key_easing","clip":"1","time":"0","easing":tag});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(edit).unwrap(), wire);
    }
    for bad in [json!("Linear"), json!(null), json!({"linear":null})] {
        assert!(
            serde_json::from_value::<Edit>(json!({"edit":"set_clip_crop_key_easing",
            "clip":"1","time":"0","easing":bad}))
            .is_err()
        );
    }
    assert!(
        serde_json::from_value::<Edit>(
            json!({"edit":"remove_clip_crop_key","clip":"1","time":"0","easing":"hold"})
        )
        .is_err()
    );
    let key = json!({"time":"-9223372036854775808","value":["-0",null,"1.5",null],"easing":"hold"});
    let raw: ClipCropKey = serde_json::from_value(key.clone()).unwrap();
    assert_eq!(serde_json::to_value(raw).unwrap(), key);
    for value in [
        None,
        Some(json!(null)),
        Some(json!([null, null, null])),
        Some(json!([null, null, null, null, null])),
    ] {
        let mut bad = key.clone();
        if let Some(value) = value {
            bad["value"] = value;
        } else {
            bad.as_object_mut().unwrap().remove("value");
        }
        assert!(serde_json::from_value::<ClipCropKey>(bad).is_err());
    }
    let old = json!({"id":"1","track":"2","track_index":"0","locked":false,
        "name":null,"name_truncated":false,"start":"0","duration":"1"});
    let row: ClipInfo = serde_json::from_value(old.clone()).unwrap();
    assert!(row.crop_keys.is_none());
    assert_eq!(serde_json::to_value(row).unwrap(), old);
    let mut channel = ct_model::Animatable::constant([0.0; 4]);
    for index in 0..65 {
        channel.set_at(ct_model::Time(index), [0.0; 4], true);
    }
    channel.keyframes.reverse();
    channel.keyframes[0].value = [-0.0, f32::NAN, 1.5, f32::INFINITY];
    let raw = ClipCropKeys::from_saved(&channel);
    assert_eq!(
        (raw.key_count, raw.keys.len(), raw.keys_truncated),
        (U64(65), 64, true)
    );
    assert_eq!(raw.keys[0].time, I64(64));
    assert_eq!(raw.keys[0].value[0].as_ref().unwrap().as_str(), "-0");
    assert_eq!(raw.keys[0].value[2].as_ref().unwrap().as_str(), "1.5");
    assert!(raw.keys[0].value[1].is_none() && raw.keys[0].value[3].is_none());
    let mut schema = json!({"properties":{"time":{"old":true},"left_ppm":{"old":true},"easing":{"old":true}},"allOf":[{"old":true}]});
    let properties = schema["properties"].clone();
    extend(&mut schema);
    assert_eq!(schema["properties"], properties);
    assert_eq!(schema["allOf"][0], json!({"old":true}));
    for (index, tag) in [
        "upsert_clip_crop_key",
        "remove_clip_crop_key",
        "set_clip_crop_key_easing",
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(
            schema["allOf"][index + 1]["then"]["properties"]["edit"]["const"],
            *tag
        );
        assert_eq!(
            schema["allOf"][index + 1]["then"]["additionalProperties"],
            false
        );
        assert!(
            Capabilities::default()
                .batch_edits
                .contains(&tag.to_string())
        );
    }
    assert_eq!(
        schema["allOf"][1]["then"]["required"],
        json!([
            "edit",
            "clip",
            "time",
            "left_ppm",
            "top_ppm",
            "right_ppm",
            "bottom_ppm"
        ])
    );
    assert_eq!(
        schema["allOf"][2]["then"]["required"],
        json!(["edit", "clip", "time"])
    );
    assert_eq!(
        schema["allOf"][3]["then"]["required"],
        json!(["edit", "clip", "time", "easing"])
    );
}
