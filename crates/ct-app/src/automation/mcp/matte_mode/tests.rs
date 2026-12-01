use super::*;
use crate::automation::protocol::*;

#[test]
fn matte_mode_wire_is_strict_positive_closed_and_leaves_shared_properties_exact() {
    for label in ["alpha", "alpha_inverted", "luma", "luma_inverted"] {
        let wire =
            json!({"edit":"set_clip_matte_mode","clip":"18446744073709551615","matte_mode":label});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(edit).unwrap(), wire);
    }
    let wire = json!({"edit":"set_clip_matte_mode","clip":"1","matte_mode":"alpha"});
    for field in ["clip", "matte_mode"] {
        let mut bad = wire.clone();
        bad.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Edit>(bad).is_err());
        for value in [
            json!(null),
            json!(1),
            json!("01"),
            json!("+1"),
            json!("-0"),
            json!("1.0"),
            json!("18446744073709551616"),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
    }
    for mode in [
        json!("Alpha"),
        json!("luma-inverted"),
        json!("none"),
        json!({"alpha":null}),
        json!(["alpha"]),
    ] {
        let mut bad = wire.clone();
        bad["matte_mode"] = mode;
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for extra in ["matte_track", "media", "source", "path", "mode", "grant"] {
        let mut bad = wire.clone();
        bad[extra] = json!("9");
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    assert!(
        serde_json::from_str::<Edit>(
            r#"{"edit":"set_clip_matte_mode","clip":"1","matte_mode":"alpha","matte_mode":"luma"}"#
        )
        .is_err()
    );
    assert_eq!(
        Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![Edit::SetClipMatteMode {
                    clip: U64(0),
                    matte_mode: ClipMatteMode::Alpha
                }]
            }
        }
        .validate()
        .unwrap_err()
        .code,
        Code::InvalidEdit
    );
    let result = EditResult::SetClipMatteMode { clip: U64(1) };
    let value = serde_json::to_value(&result).unwrap();
    assert_eq!(value, json!({"edit":"set_clip_matte_mode","clip":"1"}));
    assert_eq!(serde_json::from_value::<EditResult>(value).unwrap(), result);
    let mut schema = json!({"properties":{"clip":{"old":true},"mode":{"old":true},"source":{"old":true}},"allOf":[{"old":true}]});
    let before = schema.clone();
    extend(&mut schema);
    assert_eq!(schema["properties"], before["properties"]);
    assert_eq!(schema["allOf"][0], before["allOf"][0]);
    assert_eq!(schema["allOf"].as_array().unwrap().len(), 2);
    let branch = &schema["allOf"][1]["then"];
    assert_eq!(branch["required"], json!(["edit", "clip", "matte_mode"]));
    assert_eq!(branch["additionalProperties"], false);
    assert_eq!(branch["properties"].as_object().unwrap().len(), 3);
    assert_eq!(branch["properties"]["clip"]["pattern"], "^[1-9][0-9]*$");
    assert_eq!(branch["properties"]["clip"]["maxLength"], 20);
    assert_eq!(
        branch["properties"]["matte_mode"]["enum"],
        json!(["alpha", "alpha_inverted", "luma", "luma_inverted"])
    );
    assert!(
        Capabilities::default()
            .batch_edits
            .contains(&"set_clip_matte_mode".to_owned())
    );
}
