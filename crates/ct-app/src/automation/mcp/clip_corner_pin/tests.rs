use super::*;
use crate::automation::protocol::*;

fn request(edit: Edit) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(1),
        document: None,
        command: Command::EditBatch {
            operations: vec![edit],
        },
    }
}

#[test]
fn corner_pin_wire_and_closed_mcp_keep_existing_corner_radius_and_coordinate_branches() {
    let point = json!({"x_ppm":"-2000000","y_ppm":"3000000"});
    let wire = json!({"edit":"set_clip_corner_pin","clip":"18446744073709551615","corners":[point.clone(),point.clone(),point.clone(),point]});
    let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
    assert!(request(edit).validate().is_ok());
    for tag in ["set_clip_corner_pin", "clear_clip_corner_pin"] {
        let valid = if tag.starts_with("set") {
            wire.clone()
        } else {
            json!({"edit":tag,"clip":"1"})
        };
        assert!(
            request(serde_json::from_value(valid.clone()).unwrap())
                .validate()
                .is_ok()
        );
        for field in valid.as_object().unwrap().keys() {
            let mut missing = valid.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(missing).is_err());
        }
        let mut zero = valid.clone();
        zero["clip"] = json!("0");
        assert_eq!(
            request(serde_json::from_value(zero).unwrap())
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidEdit
        );
        let mut extra = valid;
        extra["radius_millipixels"] = json!("12");
        assert!(serde_json::from_value::<Edit>(extra).is_err());
    }
    for bad in [
        json!(1),
        json!("01"),
        json!("+1"),
        json!("-0"),
        json!("1.0"),
        json!(null),
    ] {
        let mut invalid = wire.clone();
        invalid["corners"][0]["x_ppm"] = bad;
        assert!(serde_json::from_value::<Edit>(invalid).is_err());
    }
    for bad in ["-2000001", "3000001", "9223372036854775807"] {
        let mut invalid = wire.clone();
        invalid["corners"][0]["y_ppm"] = json!(bad);
        assert_eq!(
            request(serde_json::from_value(invalid).unwrap())
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidEdit
        );
    }
    for count in [0, 3, 5] {
        let mut invalid = wire.clone();
        invalid["corners"] = json!(vec![json!({"x_ppm":"0","y_ppm":"0"}); count]);
        assert!(serde_json::from_value::<Edit>(invalid).is_err());
    }
    for field in ["x_ppm", "y_ppm"] {
        let mut missing = wire.clone();
        missing["corners"][0].as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Edit>(missing).is_err());
    }
    let mut extra = wire.clone();
    extra["corners"][0]["x"] = json!("0");
    assert!(serde_json::from_value::<Edit>(extra).is_err());
    let mut clear_extra = json!({"edit":"clear_clip_corner_pin","clip":"1"});
    clear_extra["corners"] = wire["corners"].clone();
    assert!(serde_json::from_value::<Edit>(clear_extra).is_err());
    for result in [
        EditResult::SetClipCornerPin { clip: U64(7) },
        EditResult::ClearClipCornerPin { clip: U64(7) },
    ] {
        assert_eq!(
            serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
            result
        );
    }

    let mut schema = json!({"properties":{"clip":super::super::unsigned_schema(),
        "radius_millipixels":{"retained":true},"x_ppm":{"old":"hotspot"},"y_ppm":{"old":"hotspot"},
        "points":{"old":"path"},"time":super::super::signed_schema()},"allOf":[{"old":true}]});
    let prior = schema.clone();
    extend(&mut schema);
    for (key, value) in prior["properties"].as_object().unwrap() {
        assert_eq!(&schema["properties"][key], value);
    }
    assert_eq!(schema["allOf"][0], prior["allOf"][0]);
    assert_eq!(schema["allOf"].as_array().unwrap().len(), 3);
    for (index, tag) in ["set_clip_corner_pin", "clear_clip_corner_pin"]
        .into_iter()
        .enumerate()
    {
        let rule = &schema["allOf"][index + 1]["then"];
        assert_eq!(rule["properties"]["edit"]["const"], tag);
        assert_eq!(rule["additionalProperties"], false);
        assert_eq!(rule["properties"]["clip"]["pattern"], "^[1-9][0-9]*$");
        assert_eq!(
            rule["properties"].as_object().unwrap().len(),
            if index == 0 { 3 } else { 2 }
        );
    }
    let points = &schema["allOf"][1]["then"]["properties"]["corners"];
    assert_eq!(points["minItems"], 4);
    assert_eq!(points["maxItems"], 4);
    assert_eq!(points["items"]["additionalProperties"], false);
    assert_eq!(points["items"]["required"], json!(["x_ppm", "y_ppm"]));
    assert_eq!(points["items"]["properties"]["x_ppm"], coordinate());
    assert_eq!(points["items"]["properties"]["y_ppm"], coordinate());
    let connected = super::super::tool();
    let edit =
        &connected["inputSchema"]["properties"]["command"]["properties"]["operations"]["items"];
    for tag in [
        "set_clip_corner_pin",
        "clear_clip_corner_pin",
        "set_clip_corners",
        "clear_clip_corners",
    ] {
        assert!(
            edit["properties"]["edit"]["enum"]
                .as_array()
                .unwrap()
                .contains(&json!(tag))
        );
        assert!(
            edit["allOf"]
                .as_array()
                .unwrap()
                .iter()
                .any(|rule| rule["if"]["properties"]["edit"]["const"] == tag)
        );
        assert!(
            Capabilities::default()
                .batch_edits
                .iter()
                .any(|value| value == tag)
        );
    }
}
