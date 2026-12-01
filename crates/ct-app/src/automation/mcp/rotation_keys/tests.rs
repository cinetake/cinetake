use super::*;
use crate::automation::protocol::*;
#[test]
fn rotation_keys_wire_raw_null_bounds_and_closed_schema_preserve_shared_fields() {
    for value in ["-3600000", "0", "3600000"] {
        let wire = json!({"edit":"upsert_clip_rotation_key","clip":"18446744073709551615","time":"0","millidegrees":value});
        let parsed: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), wire);
    }
    for easing in ["linear", "ease_in", "ease_out", "ease_in_out", "hold"] {
        let wire =
            json!({"edit":"set_clip_rotation_key_easing","clip":"1","time":"0","easing":easing});
        let parsed: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), wire);
    }
    for bad in [
        json!({"edit":"upsert_clip_rotation_key","clip":"1","time":0,"millidegrees":"0"}),
        json!({"edit":"upsert_clip_rotation_key","clip":"01","time":"0","millidegrees":"0"}),
        json!({"edit":"upsert_clip_rotation_key","clip":"1","time":"01","millidegrees":"0"}),
        json!({"edit":"upsert_clip_rotation_key","clip":"1","time":"0","millidegrees":"-0"}),
        json!({"edit":"upsert_clip_rotation_key","clip":"1","time":"0","millidegrees":"+1"}),
        json!({"edit":"upsert_clip_rotation_key","clip":"1","time":"0","millidegrees":null}),
        json!({"edit":"upsert_clip_rotation_key","clip":"1","time":"0"}),
        json!({"edit":"remove_clip_rotation_key","clip":"1","time":"0","millidegrees":"1"}),
        json!({"edit":"set_clip_rotation_key_easing","clip":"1","time":"0","easing":"Linear"}),
        json!({"edit":"set_clip_rotation_key_easing","clip":"1","time":"0","easing":null}),
        json!({"edit":"set_clip_rotation_key_easing","clip":"1","time":"0"}),
    ] {
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for (clip, time, millidegrees) in [(0, 0, 0), (1, -1, 0), (1, 0, -3600001), (1, 0, 3600001)] {
        assert!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::EditBatch {
                    operations: vec![Edit::UpsertClipRotationKey {
                        clip: U64(clip),
                        time: I64(time),
                        millidegrees: I64(millidegrees),
                    }]
                },
            }
            .validate()
            .is_err()
        );
    }
    for operation in [
        Edit::RemoveClipRotationKey {
            clip: U64(0),
            time: I64(0),
        },
        Edit::SetClipRotationKeyEasing {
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
    let old = json!({"id":"1","track":"2","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"1"});
    let row: ClipInfo = serde_json::from_value(old.clone()).unwrap();
    assert!(row.rotation_keys.is_none());
    assert_eq!(serde_json::to_value(row).unwrap(), old);
    let mut channel = ct_model::Animatable::constant(0.0_f32);
    for index in 0..65 {
        channel.set_at(ct_model::Time(index), 7200.0, true);
    }
    channel.keyframes[0].time = ct_model::Time(-7);
    channel.keyframes[0].value = f32::NAN;
    channel.keyframes[1].value = -0.0;
    let raw = ClipRotationKeys::from_saved(&channel);
    assert_eq!(
        (raw.key_count, raw.keys.len(), raw.keys_truncated),
        (U64(65), 64, true)
    );
    assert_eq!(raw.keys[0].time, I64(-7));
    assert!(raw.keys[0].value.is_none());
    assert_eq!(raw.keys[1].value.as_ref().unwrap().as_str(), "-0");
    assert_eq!(raw.keys[2].value.as_ref().unwrap().as_str(), "7200");
    let mut key = serde_json::to_value(&raw.keys[0]).unwrap();
    assert!(key["value"].is_null());
    assert_eq!(
        serde_json::from_value::<ClipRotationKey>(key.clone()).unwrap(),
        raw.keys[0]
    );
    key.as_object_mut().unwrap().remove("value");
    assert!(serde_json::from_value::<ClipRotationKey>(key).is_err());
    for value in [json!(1), json!("1.0"), json!("NaN"), json!("inf")] {
        assert!(
            serde_json::from_value::<ClipRotationKey>(json!({
                "time":"0", "value":value, "easing":"linear",
            }))
            .is_err()
        );
    }
    let mut schema = json!({"properties":{"millidegrees":{"old":true},"time":{"old":true},"easing":{"old":true}},"allOf":[{"old":true}]});
    let before = schema.clone();
    extend(&mut schema);
    assert_eq!(schema["properties"], before["properties"]);
    assert_eq!(schema["allOf"][0], before["allOf"][0]);
    for (index, fields) in [
        json!(["edit", "clip", "time", "millidegrees"]),
        json!(["edit", "clip", "time"]),
        json!(["edit", "clip", "time", "easing"]),
    ]
    .iter()
    .enumerate()
    {
        let branch = &schema["allOf"][index + 1]["then"];
        assert_eq!(&branch["required"], fields);
        assert_eq!(branch["additionalProperties"], false);
        assert_eq!(branch["properties"]["clip"]["pattern"], "^[1-9][0-9]*$");
        assert_eq!(
            branch["properties"]["time"]["pattern"],
            "^(?:0|[1-9][0-9]*)$"
        );
    }
    assert_eq!(
        schema["allOf"][1]["then"]["properties"]["millidegrees"]["pattern"],
        "^(?:0|-?(?:[1-9][0-9]{0,5}|[12][0-9]{6}|3[0-5][0-9]{5}|3600000))$"
    );
    for tag in [
        "upsert_clip_rotation_key",
        "remove_clip_rotation_key",
        "set_clip_rotation_key_easing",
    ] {
        assert!(
            Capabilities::default()
                .batch_edits
                .contains(&tag.to_owned())
        );
    }
}
