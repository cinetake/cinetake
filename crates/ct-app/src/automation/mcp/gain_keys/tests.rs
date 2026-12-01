use super::*;
use crate::automation::protocol::*;
#[test]
fn gain_keys_wire_raw_required_nullable_values_and_closed_schema_preserve_old_rules() {
    for wire in [
        json!({"edit":"upsert_clip_gain_key","clip":"18446744073709551615","time":"9223372036854775807","gain_ppm":"4000000"}),
        json!({"edit":"remove_clip_gain_key","clip":"1","time":"0"}),
    ] {
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(edit).unwrap(), wire);
    }
    for easing in ["linear", "ease_in", "ease_out", "ease_in_out", "hold"] {
        let wire = json!({"edit":"set_clip_gain_key_easing","clip":"1","time":"0","easing":easing});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(edit).unwrap(), wire);
    }
    let valid = json!({"edit":"upsert_clip_gain_key","clip":"1","time":"0","gain_ppm":"1000000"});
    for field in ["clip", "time", "gain_ppm"] {
        for invalid in [
            json!(null),
            json!(1),
            json!("01"),
            json!("+1"),
            json!("-0"),
            json!("1.0"),
            json!("18446744073709551616"),
        ] {
            let mut bad = valid.clone();
            bad[field] = invalid;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        let mut missing = valid.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Edit>(missing).is_err());
    }
    for bad in [
        json!({"edit":"upsert_clip_gain_key","clip":"1","time":"0","gain_ppm":"0","easing":"hold"}),
        json!({"edit":"remove_clip_gain_key","clip":"1","time":"0","gain_ppm":"0"}),
        json!({"edit":"set_clip_gain_key_easing","clip":"1","time":"0","easing":"Linear"}),
        json!({"edit":"set_clip_gain_key_easing","clip":"1","time":"0"}),
        json!({"edit":"set_clip_gain_key_easing","clip":"1","time":"0","easing":null}),
    ] {
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for operation in [
        Edit::UpsertClipGainKey {
            clip: U64(1),
            time: I64(0),
            gain_ppm: U64(4000001),
        },
        Edit::UpsertClipGainKey {
            clip: U64(1),
            time: I64(-1),
            gain_ppm: U64(0),
        },
        Edit::RemoveClipGainKey {
            clip: U64(0),
            time: I64(0),
        },
        Edit::SetClipGainKeyEasing {
            clip: U64(0),
            time: I64(0),
            easing: TransitionEasing::Hold,
        },
    ] {
        assert_eq!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::EditBatch {
                    operations: vec![operation]
                }
            }
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidEdit
        );
    }
    let old = json!({"id":"1","track":"2","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"1"});
    let row: ClipInfo = serde_json::from_value(old.clone()).unwrap();
    assert!(row.audio_gain_keys.is_none());
    assert_eq!(serde_json::to_value(row).unwrap(), old);
    let mut channel = ct_model::Animatable::constant(1.0_f32);
    for index in 0..65 {
        channel.set_at(ct_model::Time(index), 1.0, true);
    }
    channel.keyframes.reverse();
    channel.keyframes[0].value = f32::NAN;
    channel.keyframes[1].value = -0.0;
    channel.keyframes[2].value = -5.25;
    channel.keyframes[3].value = 9.5;
    let raw = ClipGainKeys::from_saved(&channel);
    assert_eq!(raw.key_count, U64(65));
    assert_eq!(raw.keys.len(), 64);
    assert!(raw.keys_truncated);
    assert_eq!(raw.keys[0].time, I64(64));
    assert!(raw.keys[0].value.is_none());
    for (index, expected) in [(1, "-0"), (2, "-5.25"), (3, "9.5")] {
        assert_eq!(raw.keys[index].value.as_ref().unwrap().as_str(), expected);
    }
    let wire = json!({"time":"-9223372036854775808","value":null,"easing":"hold"});
    let key: ClipGainKey = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(key).unwrap(), wire);
    let mut missing = wire.clone();
    missing.as_object_mut().unwrap().remove("value");
    assert!(serde_json::from_value::<ClipGainKey>(missing).is_err());
    for value in [
        json!(0.5),
        json!("NaN"),
        json!("inf"),
        json!("1.0"),
        json!("01"),
    ] {
        let mut bad = wire.clone();
        bad["value"] = value;
        assert!(serde_json::from_value::<ClipGainKey>(bad).is_err());
    }
    let mut schema = json!({"properties":{"gain_ppm":{"old":true},"time":{"old":true},"easing":{"old":true}},"allOf":[{"old":true}]});
    let before = schema["properties"].clone();
    extend(&mut schema);
    assert_eq!(schema["properties"], before);
    assert_eq!(schema["allOf"][0], json!({"old":true}));
    for (index, tag) in [
        "upsert_clip_gain_key",
        "remove_clip_gain_key",
        "set_clip_gain_key_easing",
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            schema["allOf"][index + 1]["then"]["additionalProperties"],
            false
        );
        assert!(
            Capabilities::default()
                .batch_edits
                .contains(&tag.to_owned())
        );
    }
    assert_eq!(
        schema["allOf"][1]["then"]["required"],
        json!(["edit", "clip", "time", "gain_ppm"])
    );
    assert_eq!(
        schema["allOf"][3]["then"]["required"],
        json!(["edit", "clip", "time", "easing"])
    );
    assert_eq!(
        schema["allOf"][1]["then"]["properties"]["gain_ppm"]["maxLength"],
        7
    );
    for result in [
        EditResult::UpsertClipGainKey { clip: U64(1) },
        EditResult::RemoveClipGainKey { clip: U64(1) },
        EditResult::SetClipGainKeyEasing { clip: U64(1) },
    ] {
        assert_eq!(
            serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
            result
        );
    }
}
