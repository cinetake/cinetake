use super::*;
use crate::automation::protocol::*;

#[test]
fn position_key_wire_raw_components_and_local_schemas_are_strict_and_additive() {
    for wire in [
        json!({"edit":"upsert_clip_position_key","clip":"18446744073709551615","time":"9223372036854775807","x_millipixels":"-100000000","y_millipixels":"100000000"}),
        json!({"edit":"remove_clip_position_key","clip":"1","time":"0"}),
    ] {
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(edit).unwrap(), wire);
    }
    for easing in ["linear", "ease_in", "ease_out", "ease_in_out", "hold"] {
        let wire =
            json!({"edit":"set_clip_position_key_easing","clip":"1","time":"0","easing":easing});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(edit).unwrap(), wire);
    }
    let valid = json!({"edit":"upsert_clip_position_key","clip":"1","time":"0","x_millipixels":"0","y_millipixels":"0"});
    for (field, value) in [
        ("clip", json!(1)),
        ("clip", json!("01")),
        ("time", json!(0)),
        ("time", json!("01")),
        ("x_millipixels", json!("-0")),
        ("x_millipixels", json!("+1")),
        ("x_millipixels", json!("1.5")),
        ("y_millipixels", Value::Null),
        ("easing", json!("linear")),
    ] {
        let mut bad = valid.clone();
        bad[field] = value;
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for field in ["clip", "time", "x_millipixels", "y_millipixels"] {
        let mut bad = valid.clone();
        bad.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for bad in [
        json!({"edit":"remove_clip_position_key","clip":"1","time":"0","x_millipixels":"0"}),
        json!({"edit":"set_clip_position_key_easing","clip":"1","time":"0"}),
        json!({"edit":"set_clip_position_key_easing","clip":"1","time":"0","easing":"Linear"}),
    ] {
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for wire in [
        json!({"edit":"upsert_clip_position_key","clip":"0","time":"0","x_millipixels":"0","y_millipixels":"0"}),
        json!({"edit":"upsert_clip_position_key","clip":"1","time":"0","x_millipixels":"-100000001","y_millipixels":"0"}),
        json!({"edit":"upsert_clip_position_key","clip":"1","time":"0","x_millipixels":"0","y_millipixels":"100000001"}),
        json!({"edit":"remove_clip_position_key","clip":"1","time":"-1"}),
        json!({"edit":"set_clip_position_key_easing","clip":"0","time":"0","easing":"hold"}),
    ] {
        let edit: Edit = serde_json::from_value(wire).unwrap();
        let request = Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![edit],
            },
        };
        assert_eq!(request.validate().unwrap_err().code, Code::InvalidEdit);
    }
    for result in [
        EditResult::UpsertClipPositionKey { clip: U64(1) },
        EditResult::RemoveClipPositionKey { clip: U64(1) },
        EditResult::SetClipPositionKeyEasing { clip: U64(1) },
    ] {
        let wire = serde_json::to_value(&result).unwrap();
        assert_eq!(serde_json::from_value::<EditResult>(wire).unwrap(), result);
    }
    let raw = json!({"time":"-9223372036854775808","value":["-0",null],"easing":"hold"});
    let key: ClipPositionKey = serde_json::from_value(raw.clone()).unwrap();
    assert_eq!(serde_json::to_value(key).unwrap(), raw);
    for value in [
        json!(null),
        json!([]),
        json!([null]),
        json!([null, null, null]),
        json!([0, null]),
    ] {
        let mut bad = raw.clone();
        bad["value"] = value;
        assert!(serde_json::from_value::<ClipPositionKey>(bad).is_err());
    }
    let mut missing = raw.clone();
    missing.as_object_mut().unwrap().remove("value");
    assert!(serde_json::from_value::<ClipPositionKey>(missing).is_err());
    let mut channel = ct_model::Animatable::constant([0.0; 2]);
    for index in 0..65 {
        channel.set_at(ct_model::Time(index), [-0.0, 123456.75], true);
    }
    channel.keyframes[0].time = ct_model::Time(-7);
    channel.keyframes[1].time = ct_model::Time(-7);
    channel.keyframes[1].value[0] = f32::NAN;
    channel.keyframes[2].value[1] = f32::INFINITY;
    let saved = ClipPositionKeys::from_saved(&channel);
    assert_eq!(
        (saved.key_count, saved.keys.len(), saved.keys_truncated),
        (U64(65), 64, true)
    );
    assert_eq!(saved.keys[0].time, I64(-7));
    assert_eq!(saved.keys[1].time, I64(-7));
    assert_eq!(saved.keys[0].value[0].as_ref().unwrap().as_str(), "-0");
    assert_eq!(
        saved.keys[0].value[1].as_ref().unwrap().as_str(),
        "123456.75"
    );
    assert!(saved.keys[1].value[0].is_none());
    assert!(saved.keys[1].value[1].is_some());
    assert!(saved.keys[2].value[0].is_some());
    assert!(saved.keys[2].value[1].is_none());
    let old = json!({"id":"1","track":"2","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"1"});
    let row: ClipInfo = serde_json::from_value(old.clone()).unwrap();
    assert!(row.position_keys.is_none());
    assert_eq!(serde_json::to_value(row).unwrap(), old);
    let mut schema = json!({"properties":{"x_millipixels":{"old":1},"y_millipixels":{"old":2},"time":{"old":3},"easing":{"old":4}},"allOf":[{"old":true}]});
    let shared = schema["properties"].clone();
    extend(&mut schema);
    assert_eq!(schema["properties"], shared);
    assert_eq!(schema["allOf"][0], json!({"old":true}));
    for (index, tag) in [
        "upsert_clip_position_key",
        "remove_clip_position_key",
        "set_clip_position_key_easing",
    ]
    .into_iter()
    .enumerate()
    {
        assert!(
            Capabilities::default()
                .batch_edits
                .contains(&tag.to_owned())
        );
        assert_eq!(
            schema["allOf"][index + 1]["if"]["properties"]["edit"]["const"],
            tag
        );
        assert_eq!(
            schema["allOf"][index + 1]["then"]["additionalProperties"],
            false
        );
    }
    assert_eq!(
        schema["allOf"][1]["then"]["properties"]["x_millipixels"],
        super::super::millipixels_schema()
    );
    assert_eq!(
        schema["allOf"][3]["then"]["required"],
        json!(["edit", "clip", "time", "easing"])
    );
}
