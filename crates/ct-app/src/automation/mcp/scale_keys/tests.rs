use super::*;
use crate::automation::protocol::*;

#[test]
fn scale_keys_strict_wire_raw_saved_metadata_and_closed_schema_preserve_shared_rules() {
    for wire in [
        json!({"edit":"upsert_clip_scale_key","clip":"18446744073709551615","time":"0","scale_ppm":"10000"}),
        json!({"edit":"upsert_clip_scale_key","clip":"1","time":"9223372036854775807","scale_ppm":"20000000"}),
        json!({"edit":"remove_clip_scale_key","clip":"1","time":"0"}),
    ] {
        let parsed: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), wire);
    }
    for tag in ["linear", "ease_in", "ease_out", "ease_in_out", "hold"] {
        let wire = json!({"edit":"set_clip_scale_key_easing","clip":"1","time":"0","easing":tag});
        let parsed: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), wire);
    }
    for (tag, result) in [
        (
            "upsert_clip_scale_key",
            EditResult::UpsertClipScaleKey { clip: U64(1) },
        ),
        (
            "remove_clip_scale_key",
            EditResult::RemoveClipScaleKey { clip: U64(1) },
        ),
        (
            "set_clip_scale_key_easing",
            EditResult::SetClipScaleKeyEasing { clip: U64(1) },
        ),
    ] {
        let wire = serde_json::to_value(&result).unwrap();
        assert_eq!(wire, json!({"edit":tag,"clip":"1"}));
        assert_eq!(serde_json::from_value::<EditResult>(wire).unwrap(), result);
    }
    for bad in [
        json!({"edit":"upsert_clip_scale_key","clip":"1","time":0,"scale_ppm":"10000"}),
        json!({"edit":"upsert_clip_scale_key","clip":"01","time":"0","scale_ppm":"10000"}),
        json!({"edit":"upsert_clip_scale_key","clip":"1","time":"01","scale_ppm":"10000"}),
        json!({"edit":"upsert_clip_scale_key","clip":"1","time":"0","scale_ppm":10000}),
        json!({"edit":"upsert_clip_scale_key","clip":"1","time":"0","scale_ppm":"+10000"}),
        json!({"edit":"upsert_clip_scale_key","clip":"1","time":"0"}),
        json!({"edit":"remove_clip_scale_key","clip":"1","time":"0","scale_ppm":"10000"}),
        json!({"edit":"set_clip_scale_key_easing","clip":"1","time":"0","easing":"Linear"}),
        json!({"edit":"set_clip_scale_key_easing","clip":"1","time":"0","easing":null}),
        json!({"edit":"set_clip_scale_key_easing","clip":"1","time":"0","easing":"hold","scale_ppm":"10000"}),
    ] {
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for operation in [
        Edit::UpsertClipScaleKey {
            clip: U64(0),
            time: I64(0),
            scale_ppm: U64(10000),
        },
        Edit::UpsertClipScaleKey {
            clip: U64(1),
            time: I64(-1),
            scale_ppm: U64(10000),
        },
        Edit::UpsertClipScaleKey {
            clip: U64(1),
            time: I64(0),
            scale_ppm: U64(9999),
        },
        Edit::UpsertClipScaleKey {
            clip: U64(1),
            time: I64(0),
            scale_ppm: U64(20000001),
        },
        Edit::RemoveClipScaleKey {
            clip: U64(0),
            time: I64(0),
        },
        Edit::SetClipScaleKeyEasing {
            clip: U64(1),
            time: I64(-1),
            easing: TransitionEasing::Hold,
        },
    ] {
        assert!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::EditBatch {
                    operations: vec![operation]
                },
            }
            .validate()
            .is_err()
        );
    }
    let key = json!({"time":"-9223372036854775808","value":null,"easing":"hold"});
    let raw: ClipScaleKey = serde_json::from_value(key.clone()).unwrap();
    assert_eq!(serde_json::to_value(raw).unwrap(), key);
    let mut missing = key;
    missing.as_object_mut().unwrap().remove("value");
    assert!(serde_json::from_value::<ClipScaleKey>(missing).is_err());
    let old = json!({"id":"1","track":"2","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"1"});
    let row: ClipInfo = serde_json::from_value(old.clone()).unwrap();
    assert!(row.scale_keys.is_none());
    assert_eq!(serde_json::to_value(row).unwrap(), old);
    let mut channel = ct_model::Animatable::constant(f32::NAN);
    for index in 0..65 {
        channel.set_at(ct_model::Time(index), 1.0, true);
    }
    channel.keyframes[0].value = f32::INFINITY;
    channel.keyframes[1].value = -0.0;
    channel.keyframes[2].value = -31.5;
    channel.keyframes.reverse();
    let raw = ClipScaleKeys::from_saved(&channel);
    assert_eq!(
        (raw.key_count, raw.keys.len(), raw.keys_truncated),
        (U64(65), 64, true)
    );
    assert_eq!(raw.keys[0].time, I64(64));
    assert_eq!(raw.keys[62].value.as_ref().unwrap().as_str(), "-31.5");
    assert_eq!(raw.keys[63].value.as_ref().unwrap().as_str(), "-0");
    channel.keyframes.reverse();
    assert!(ClipScaleKeys::from_saved(&channel).keys[0].value.is_none());
    let mut schema = json!({"properties":{"time":{"old":true},"scale_ppm":{"old":true},"easing":{"old":true}},"allOf":[{"old":true}]});
    let old_properties = schema["properties"].clone();
    extend(&mut schema);
    assert_eq!(schema["properties"], old_properties);
    assert_eq!(schema["allOf"][0], json!({"old":true}));
    assert_eq!(
        schema["allOf"][1]["then"]["required"],
        json!(["edit", "clip", "time", "scale_ppm"])
    );
    assert_eq!(
        schema["allOf"][2]["then"]["required"],
        json!(["edit", "clip", "time"])
    );
    assert_eq!(
        schema["allOf"][3]["then"]["required"],
        json!(["edit", "clip", "time", "easing"])
    );
    for branch in &schema["allOf"].as_array().unwrap()[1..] {
        assert_eq!(branch["then"]["additionalProperties"], false);
        assert_eq!(
            branch["then"]["properties"]["clip"]["pattern"],
            "^[1-9][0-9]*$"
        );
    }
    assert_eq!(
        schema["allOf"][1]["then"]["properties"]["scale_ppm"]["pattern"],
        "^(?:[1-9][0-9]{4,6}|1[0-9]{7}|20000000)$"
    );
    for command in [
        "upsert_clip_scale_key",
        "remove_clip_scale_key",
        "set_clip_scale_key_easing",
    ] {
        assert!(
            Capabilities::default()
                .batch_edits
                .contains(&command.to_owned())
        );
    }
}
