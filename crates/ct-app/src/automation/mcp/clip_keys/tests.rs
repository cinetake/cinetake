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
fn key_page_wire_and_mcp_are_strict_and_preserve_existing_channel_and_time_schemas() {
    let wire = json!({"command":"inspect_clip_keys","clip":"18446744073709551615","animation_channel":"position","offset":"18446744073709551615","limit":64});
    for tag in [
        "position",
        "scale",
        "rotation",
        "opacity",
        "crop",
        "audio_gain",
    ] {
        let mut valid = wire.clone();
        valid["animation_channel"] = json!(tag);
        let command: Command = serde_json::from_value(valid.clone()).unwrap();
        assert_eq!(serde_json::to_value(&command).unwrap(), valid);
        assert!(request(command).validate().is_ok());
    }
    for key in ["clip", "animation_channel", "offset", "limit"] {
        let mut missing = wire.clone();
        missing.as_object_mut().unwrap().remove(key);
        assert!(serde_json::from_value::<Command>(missing).is_err());
    }
    for (key, value) in [
        ("clip", json!(1)),
        ("clip", json!("01")),
        ("clip", json!("18446744073709551616")),
        ("animation_channel", json!("Position")),
        ("animation_channel", json!("audioGain")),
        ("animation_channel", json!("volume")),
        ("animation_channel", json!({"position":null})),
        ("animation_channel", json!(null)),
        ("offset", json!(0)),
        ("offset", json!("-1")),
        ("offset", json!("00")),
        ("offset", json!("+0")),
        ("limit", json!(1.0)),
        ("limit", json!("1")),
        ("channel", json!("position")),
        ("time", json!("0")),
    ] {
        let mut malformed = wire.clone();
        malformed[key] = value;
        assert!(serde_json::from_value::<Command>(malformed).is_err());
    }
    for (key, value) in [
        ("clip", json!("0")),
        ("limit", json!(0)),
        ("limit", json!(65)),
    ] {
        let mut invalid = wire.clone();
        invalid[key] = value;
        assert_eq!(
            request(serde_json::from_value(invalid).unwrap())
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
    }
    let scalar = json!({"kind":"scalar","value":null});
    let position = json!({"kind":"position","value":["-0",null]});
    let crop = json!({"kind":"crop","left":"-3","top":null,"right":"2","bottom":"-0"});
    for valid in [scalar.clone(), position.clone(), crop.clone()] {
        let value: ClipKeyValue = serde_json::from_value(valid.clone()).unwrap();
        assert_eq!(serde_json::to_value(value).unwrap(), valid);
        let mut extra = valid.clone();
        extra["unknown"] = json!(false);
        assert!(serde_json::from_value::<ClipKeyValue>(extra).is_err());
        for field in valid.as_object().unwrap().keys() {
            let mut missing = valid.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<ClipKeyValue>(missing).is_err());
        }
    }
    for malformed in [
        json!({"kind":"position","value":null}),
        json!({"kind":"position","value":[null]}),
        json!({"kind":"position","value":[null,null,null]}),
        json!({"kind":"crop","value":[null,null,null,null]}),
        json!({"kind":"scalar","value":"NaN"}),
        json!({"kind":"scalar","value":"inf"}),
        json!({"kind":"scalar","value":"1.0"}),
        json!({"kind":"scalar","value":1}),
    ] {
        assert!(serde_json::from_value::<ClipKeyValue>(malformed).is_err());
    }
    let info = json!({"document":{"token":"owned","instance":"1","epoch":"2","revision":"3","focus":[]},"clip":"4","animation_channel":"crop","key_count":"1","base_value":crop,"keys":[{"time":"-9223372036854775808","value":scalar,"easing":"hold"}],"next_offset":null});
    let inspection: ClipKeysInspection = serde_json::from_value(info.clone()).unwrap();
    let outcome = Outcome::ClipKeysInfo { inspection };
    let saved = serde_json::to_value(&outcome).unwrap();
    assert_eq!(saved, json!({"kind":"clip_keys_info","inspection":info}));
    assert_eq!(serde_json::from_value::<Outcome>(saved).unwrap(), outcome);
    for field in info.as_object().unwrap().keys() {
        let mut missing = info.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ClipKeysInspection>(missing).is_err());
    }
    let mut extra = info.clone();
    extra["channel"] = json!("crop");
    assert!(serde_json::from_value::<ClipKeysInspection>(extra).is_err());
    for field in ["time", "value", "easing"] {
        let mut missing = info["keys"][0].clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ClipKeyInfo>(missing).is_err());
    }
    let mut extra = info["keys"][0].clone();
    extra["sampled"] = json!(false);
    assert!(serde_json::from_value::<ClipKeyInfo>(extra).is_err());

    let mut tool = json!({"inputSchema":{"properties":{
        "document":{"anyOf":[{"type":"null"},{"type":"object","retained":true}]},
        "command":{"description":"retained help","properties":{
            "clip":super::super::unsigned_schema(),"offset":super::super::unsigned_schema(),
            "limit":{"type":"integer","minimum":1,"maximum":64},"channel":{"retained":"audio-output"},
            "time":super::super::signed_schema(),"operations":{"items":{"retained":true}}
        },"allOf":[{"retained":true}]}
    },"allOf":[{"retained":"root"}]}});
    let prior = tool.clone();
    extend(&mut tool);
    describe(&mut tool);
    let command = &tool["inputSchema"]["properties"]["command"];
    let old = &prior["inputSchema"]["properties"]["command"];
    for (key, value) in old["properties"].as_object().unwrap() {
        assert_eq!(&command["properties"][key], value);
    }
    assert_eq!(command["allOf"][0], old["allOf"][0]);
    assert_eq!(command["allOf"].as_array().unwrap().len(), 2);
    let rule = &command["allOf"][1]["then"];
    assert_eq!(
        rule["required"],
        json!(["command", "clip", "animation_channel", "offset", "limit"])
    );
    assert_eq!(rule["properties"].as_object().unwrap().len(), 5);
    assert_eq!(rule["additionalProperties"], false);
    assert_eq!(rule["properties"]["clip"]["pattern"], "^[1-9][0-9]*$");
    assert_eq!(rule["properties"]["animation_channel"], animation_channel());
    assert_eq!(
        rule["properties"]["offset"],
        super::super::unsigned_schema()
    );
    assert_eq!(
        rule["properties"]["limit"],
        json!({"type":"integer","minimum":1,"maximum":64})
    );
    assert_eq!(
        tool["inputSchema"]["allOf"][0],
        prior["inputSchema"]["allOf"][0]
    );
    assert_eq!(
        tool["inputSchema"]["allOf"][1]["then"]["required"],
        json!(["document"])
    );
    assert_eq!(
        tool["inputSchema"]["allOf"][1]["then"]["properties"]["document"],
        prior["inputSchema"]["properties"]["document"]["anyOf"][1]
    );
    assert!(
        command["description"]
            .as_str()
            .unwrap()
            .starts_with("retained help ")
    );
    let connected = super::super::tool();
    let command = &connected["inputSchema"]["properties"]["command"];
    assert!(
        command["properties"]["command"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("inspect_clip_keys"))
    );
    assert!(
        command["allOf"]
            .as_array()
            .unwrap()
            .iter()
            .any(|rule| rule["if"]["properties"]["command"]["const"] == "inspect_clip_keys")
    );
    assert!(
        Capabilities::default()
            .commands
            .iter()
            .any(|name| name == "inspect_clip_keys")
    );
}
