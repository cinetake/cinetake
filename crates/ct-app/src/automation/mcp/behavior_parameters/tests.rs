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
fn behavior_parameter_wire_is_required_canonical_bounded_and_mcp_preserves_old_amount_cycles() {
    let wire = json!({"edit":"set_clip_behavior_parameters","clip":"18446744073709551615","index":"18446744073709551615","behavior_amount_ppm":"1000000000","behavior_cycles_ppm":"100000000"});
    let parsed: Edit = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&parsed).unwrap(), wire);
    assert!(
        request(parsed).validate().is_ok(),
        "indices are resolved against actual saved rows, not a32-row wire cap"
    );
    let mut low = wire.clone();
    low["index"] = json!("0");
    low["behavior_amount_ppm"] = json!("0");
    low["behavior_cycles_ppm"] = json!("100000");
    assert!(
        request(serde_json::from_value(low).unwrap())
            .validate()
            .is_ok()
    );
    for field in [
        "clip",
        "index",
        "behavior_amount_ppm",
        "behavior_cycles_ppm",
    ] {
        let mut missing = wire.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Edit>(missing).is_err());
        for bad in [
            json!(1),
            json!(null),
            json!("01"),
            json!("+1"),
            json!("-1"),
            json!("-0"),
            json!("1.0"),
            json!("18446744073709551616"),
        ] {
            let mut malformed = wire.clone();
            malformed[field] = bad;
            assert!(serde_json::from_value::<Edit>(malformed).is_err());
        }
    }
    for (field, value) in [
        ("clip", "0"),
        ("behavior_amount_ppm", "1000000001"),
        ("behavior_cycles_ppm", "99999"),
        ("behavior_cycles_ppm", "100000001"),
    ] {
        let mut invalid = wire.clone();
        invalid[field] = json!(value);
        assert_eq!(
            request(serde_json::from_value(invalid).unwrap())
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidEdit
        );
    }
    for field in [
        "amount",
        "cycles",
        "amount_ppm",
        "cycles_ppm",
        "kind",
        "phase",
        "progress",
        "time",
        "easing",
    ] {
        let mut extra = wire.clone();
        extra[field] = json!("0");
        assert!(serde_json::from_value::<Edit>(extra).is_err());
    }
    let result = EditResult::SetClipBehaviorParameters {
        clip: U64(u64::MAX),
        index: U64(33),
    };
    assert_eq!(
        serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
        result
    );
    let mut schema = json!({"properties":{
        "amount":{"old":"visualizer"},"cycles":{"old":true},"amount_ppm":{"old":"audio"},"cycles_ppm":{"old":true},
        "index":{"old":true},"kind":{"old":true},"time":super::super::signed_schema()
    },"allOf":[{"old":true}]});
    let old = schema.clone();
    extend(&mut schema);
    for (key, value) in old["properties"].as_object().unwrap() {
        assert_eq!(&schema["properties"][key], value);
    }
    assert_eq!(schema["allOf"][0], old["allOf"][0]);
    assert_eq!(schema["allOf"].as_array().unwrap().len(), 2);
    let branch = &schema["allOf"][1]["then"];
    assert_eq!(branch["additionalProperties"], false);
    assert_eq!(
        branch["required"],
        json!([
            "edit",
            "clip",
            "index",
            "behavior_amount_ppm",
            "behavior_cycles_ppm"
        ])
    );
    assert_eq!(branch["properties"].as_object().unwrap().len(), 5);
    assert_eq!(branch["properties"]["clip"]["pattern"], "^[1-9][0-9]*$");
    assert_eq!(
        branch["properties"]["index"],
        super::super::unsigned_schema()
    );
    assert_eq!(branch["properties"]["behavior_amount_ppm"], amount());
    assert_eq!(branch["properties"]["behavior_cycles_ppm"], cycles());
    let tool = super::super::tool();
    let edit = &tool["inputSchema"]["properties"]["command"]["properties"]["operations"]["items"];
    assert!(
        edit["properties"]["edit"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("set_clip_behavior_parameters"))
    );
    assert!(edit["allOf"].as_array().unwrap().iter().any(|rule| rule["if"]["properties"]["edit"]["const"] == "set_clip_behavior_parameters"));
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|tag| tag == "set_clip_behavior_parameters")
    );
    let mut help = json!({"inputSchema":{"properties":{"command":{"description":"old help"}}}});
    describe(&mut help);
    assert!(
        help["inputSchema"]["properties"]["command"]["description"]
            .as_str()
            .unwrap()
            .starts_with("old help ")
    );
}
