use super::*;
use crate::automation::protocol::*;

fn request(command: Command) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(1),
        document: None,
        command,
    }
}

#[test]
fn progress_key_wire_targets_fields_limits_and_closed_mcp_preserve_older_schemas() {
    let wire = json!({"command":"inspect_clip_progress_keys","clip":"18446744073709551615","target":{"kind":"behavior","index":"18446744073709551615"},"offset":"18446744073709551615","limit":64});
    for target in [
        json!({"kind":"behavior","index":"0"}),
        wire["target"].clone(),
        json!({"kind":"motion_path"}),
    ] {
        let mut valid = wire.clone();
        valid["target"] = target;
        let command: Command = serde_json::from_value(valid.clone()).unwrap();
        assert_eq!(serde_json::to_value(&command).unwrap(), valid);
        assert!(request(command).validate().is_ok());
    }
    for field in ["clip", "target", "offset", "limit"] {
        let mut missing = wire.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Command>(missing).is_err());
    }
    for target in [
        json!("motion_path"),
        json!({}),
        json!({"kind":"Behavior","index":"0"}),
        json!({"kind":"behavior"}),
        json!({"kind":"behavior","index":0}),
        json!({"kind":"behavior","index":null}),
        json!({"kind":"behavior","index":"01"}),
        json!({"kind":"motion_path","index":"0"}),
        json!({"kind":"behavior","index":"0","path":true}),
    ] {
        let mut invalid = wire.clone();
        invalid["target"] = target;
        assert!(serde_json::from_value::<Command>(invalid).is_err());
    }
    for (field, value) in [
        ("clip", json!(1)),
        ("clip", json!("01")),
        ("offset", json!(0)),
        ("offset", json!("-1")),
        ("offset", json!("00")),
        ("offset", json!("18446744073709551616")),
        ("limit", json!(1.0)),
        ("limit", json!("1")),
        ("index", json!("0")),
        ("animation_channel", json!("opacity")),
    ] {
        let mut invalid = wire.clone();
        invalid[field] = value;
        assert!(serde_json::from_value::<Command>(invalid).is_err());
    }
    for (field, value) in [
        ("clip", json!("0")),
        ("limit", json!(0)),
        ("limit", json!(65)),
    ] {
        let mut invalid = wire.clone();
        invalid[field] = value;
        assert_eq!(
            request(serde_json::from_value(invalid).unwrap())
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
    }
    let key = json!({"index":"64","time":"-9223372036854775808","value":null,"easing":"hold"});
    let inspection = json!({"document":{"token":"owned-progress-pages","instance":"1","epoch":"2","revision":"3","focus":[]},"clip":"4","target":{"kind":"motion_path"},"total_count":"137","base_value":"-0","keys":[key],"next_offset":null});
    let decoded: ClipProgressKeysInspection = serde_json::from_value(inspection.clone()).unwrap();
    let outcome = Outcome::ClipProgressKeysInfo {
        inspection: decoded,
    };
    let encoded = serde_json::to_value(&outcome).unwrap();
    assert_eq!(
        encoded,
        json!({"kind":"clip_progress_keys_info","inspection":inspection})
    );
    assert_eq!(serde_json::from_value::<Outcome>(encoded).unwrap(), outcome);
    for field in inspection.as_object().unwrap().keys() {
        let mut missing = inspection.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ClipProgressKeysInspection>(missing).is_err());
    }
    for field in ["index", "time", "value", "easing"] {
        let mut missing = key.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ClipProgressKeyInfo>(missing).is_err());
    }
    for value in [json!(1), json!("NaN"), json!("1.0")] {
        let mut invalid = key.clone();
        invalid["value"] = value;
        assert!(serde_json::from_value::<ClipProgressKeyInfo>(invalid).is_err());
    }
    let mut extra = key;
    extra["normalized"] = json!(false);
    assert!(serde_json::from_value::<ClipProgressKeyInfo>(extra).is_err());
    let mut tool = json!({"inputSchema":{"properties":{
        "document":{"anyOf":[{"type":"null"},{"type":"object","old":true}]},
        "command":{"description":"old help","properties":{"clip":super::super::unsigned_schema(),"offset":super::super::unsigned_schema(),"limit":{"type":"integer","minimum":1,"maximum":64},"animation_channel":{"old":true},"operations":{"items":{"properties":{"target":{"old":"hotspot"}}}}},"allOf":[{"old":true}]}
    },"allOf":[{"old":"root"}]}});
    let previous = tool.clone();
    extend(&mut tool);
    describe(&mut tool);
    let command = &tool["inputSchema"]["properties"]["command"];
    let old = &previous["inputSchema"]["properties"]["command"];
    for (key, value) in old["properties"].as_object().unwrap() {
        assert_eq!(&command["properties"][key], value);
    }
    assert_eq!(command["allOf"][0], old["allOf"][0]);
    assert_eq!(command["allOf"].as_array().unwrap().len(), 2);
    let branch = &command["allOf"][1]["then"];
    assert_eq!(
        branch["required"],
        json!(["command", "clip", "target", "offset", "limit"])
    );
    assert_eq!(branch["additionalProperties"], false);
    assert_eq!(branch["properties"].as_object().unwrap().len(), 5);
    assert_eq!(branch["properties"]["target"], target());
    assert_eq!(branch["properties"]["clip"]["pattern"], "^[1-9][0-9]*$");
    assert_eq!(
        tool["inputSchema"]["allOf"][0],
        previous["inputSchema"]["allOf"][0]
    );
    assert_eq!(
        tool["inputSchema"]["allOf"][1]["then"]["required"],
        json!(["document"])
    );
    assert_eq!(
        tool["inputSchema"]["allOf"][1]["then"]["properties"]["document"],
        previous["inputSchema"]["properties"]["document"]["anyOf"][1]
    );
    assert!(
        command["description"]
            .as_str()
            .unwrap()
            .starts_with("old help ")
    );
    let tool = super::super::tool();
    let command = &tool["inputSchema"]["properties"]["command"];
    assert!(
        command["properties"]["command"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("inspect_clip_progress_keys"))
    );
    assert!(
        command["allOf"]
            .as_array()
            .unwrap()
            .iter()
            .any(
                |rule| rule["if"]["properties"]["command"]["const"] == "inspect_clip_progress_keys"
            )
    );
    assert!(
        Capabilities::default()
            .commands
            .iter()
            .any(|tag| tag == "inspect_clip_progress_keys")
    );
}
