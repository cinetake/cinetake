use super::*;
use crate::automation::protocol::*;

#[test]
fn cursor_hotspot_wire_requires_both_canonical_bounded_axes_and_preserves_old_shared_schema() {
    let wire = json!({"edit":"set_clip_cursor_hotspot","clip":"18446744073709551615","cursor_hotspot_x_ppm":"0","cursor_hotspot_y_ppm":"1000000"});
    let request = |edit| Request {
        version: API_VERSION,
        sequence: U64(1),
        document: None,
        command: Command::EditBatch {
            operations: vec![edit],
        },
    };
    for (x, y) in [
        (0, 0),
        (0, 1000000),
        (1000000, 0),
        (1000000, 1000000),
        (333333, 666667),
    ] {
        let mut valid = wire.clone();
        valid["cursor_hotspot_x_ppm"] = json!(x.to_string());
        valid["cursor_hotspot_y_ppm"] = json!(y.to_string());
        let edit: Edit = serde_json::from_value(valid.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), valid);
        assert!(request(edit).validate().is_ok());
    }
    for field in ["clip", "cursor_hotspot_x_ppm", "cursor_hotspot_y_ppm"] {
        let mut missing = wire.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Edit>(missing).is_err());
        for value in [
            json!(null),
            json!(0),
            json!("00"),
            json!("+1"),
            json!("-0"),
            json!("0.5"),
            json!("18446744073709551616"),
        ] {
            let mut invalid = wire.clone();
            invalid[field] = value;
            assert!(serde_json::from_value::<Edit>(invalid).is_err());
        }
    }
    for (field, value) in [
        ("clip", json!("0")),
        ("cursor_hotspot_x_ppm", json!("1000001")),
        ("cursor_hotspot_y_ppm", json!("18446744073709551615")),
    ] {
        let mut invalid = wire.clone();
        invalid[field] = value;
        assert_eq!(
            request(serde_json::from_value(invalid).unwrap())
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidEdit
        );
    }
    for field in [
        "hotspot",
        "x_ppm",
        "y_ppm",
        "path",
        "image",
        "grant",
        "cursor_shape",
        "scale_ppm",
    ] {
        let mut extra = wire.clone();
        extra[field] = json!("1");
        assert!(serde_json::from_value::<Edit>(extra).is_err());
    }
    let result = EditResult::SetClipCursorHotspot { clip: U64(1) };
    assert_eq!(
        serde_json::to_value(&result).unwrap(),
        json!({"edit":"set_clip_cursor_hotspot","clip":"1"})
    );
    let mut schema = json!({"properties":{"shape":{"old":"shape"},"x_ppm":{"old":"x"},"y_ppm":{"old":"y"},"cursor_shape":{"old":"builtin"},"scale_ppm":{"old":"scale"}},"allOf":[{"old":"condition"}]});
    let before = schema.clone();
    extend(&mut schema);
    for (field, value) in before["properties"].as_object().unwrap() {
        assert_eq!(&schema["properties"][field], value);
    }
    assert_eq!(schema["allOf"][0], before["allOf"][0]);
    let branch = &schema["allOf"][1]["then"];
    assert_eq!(
        branch["required"],
        json!([
            "edit",
            "clip",
            "cursor_hotspot_x_ppm",
            "cursor_hotspot_y_ppm"
        ])
    );
    assert_eq!(branch["additionalProperties"], false);
    assert_eq!(branch["properties"].as_object().unwrap().len(), 4);
    assert_eq!(branch["properties"]["clip"]["pattern"], "^[1-9][0-9]*$");
    for field in ["cursor_hotspot_x_ppm", "cursor_hotspot_y_ppm"] {
        assert_eq!(branch["properties"][field], ppm());
        assert_eq!(schema["properties"][field], ppm());
    }
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|tag| tag == "set_clip_cursor_hotspot")
    );
    let tool = super::super::tool();
    let operation =
        &tool["inputSchema"]["properties"]["command"]["properties"]["operations"]["items"];
    assert!(
        operation["allOf"]
            .as_array()
            .unwrap()
            .iter()
            .any(|rule| rule["if"]["properties"]["edit"]["const"] == "set_clip_cursor_hotspot")
    );
}
