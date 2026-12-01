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
fn behavior_page_wire_reuses_strict_raw_rows_and_closed_mcp_preserves_old_branches() {
    let wire = json!({"command":"inspect_clip_behaviors","clip":"18446744073709551615","offset":"18446744073709551615","limit":64});
    let command: Command = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&command).unwrap(), wire);
    assert!(request(command).validate().is_ok());
    for field in ["clip", "offset", "limit"] {
        let mut missing = wire.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Command>(missing).is_err());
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
        ("behavior_kind", json!("fade")),
    ] {
        let mut malformed = wire.clone();
        malformed[field] = value;
        assert!(serde_json::from_value::<Command>(malformed).is_err());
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
    let row = json!({"index":"33","kind":"shake","phase":"exit","amount":null,"cycles":"-7","progress":{"value":"-0","key_count":"2","first_key":"9223372036854775807","last_key":"-13"}});
    let raw: ClipBehaviorInfo = serde_json::from_value(row.clone()).unwrap();
    assert_eq!(serde_json::to_value(&raw).unwrap(), row);
    let inspection = json!({"document":{"token":"owned-behavior-pages","instance":"1","epoch":"2","revision":"3","focus":[]},"clip":"4","total_count":"137","rows":[row],"next_offset":null});
    let decoded: ClipBehaviorsInspection = serde_json::from_value(inspection.clone()).unwrap();
    let outcome = Outcome::ClipBehaviorsInfo {
        inspection: decoded,
    };
    let encoded = serde_json::to_value(&outcome).unwrap();
    assert_eq!(
        encoded,
        json!({"kind":"clip_behaviors_info","inspection":inspection})
    );
    assert_eq!(serde_json::from_value::<Outcome>(encoded).unwrap(), outcome);
    for field in inspection.as_object().unwrap().keys() {
        let mut missing = inspection.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ClipBehaviorsInspection>(missing).is_err());
    }
    let mut extra = inspection.clone();
    extra["behaviors_truncated"] = json!(false);
    assert!(serde_json::from_value::<ClipBehaviorsInspection>(extra).is_err());
    for field in ["index", "kind", "phase", "amount", "cycles", "progress"] {
        let mut missing = row.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ClipBehaviorInfo>(missing).is_err());
    }
    for field in ["value", "key_count", "first_key", "last_key"] {
        let mut missing = row.clone();
        missing["progress"].as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ClipBehaviorInfo>(missing).is_err());
    }
    let mut tool = json!({"inputSchema":{"properties":{
        "document":{"anyOf":[{"type":"null"},{"type":"object","retained":true}]},
        "command":{"description":"old help","properties":{"clip":super::super::unsigned_schema(),"offset":super::super::unsigned_schema(),"limit":{"type":"integer","minimum":1,"maximum":64},"animation_channel":{"old":true},"operations":{"old":true}},"allOf":[{"old":true}]}
    },"allOf":[{"old":"root"}]}});
    let old = tool.clone();
    extend(&mut tool);
    describe(&mut tool);
    let command = &tool["inputSchema"]["properties"]["command"];
    let previous = &old["inputSchema"]["properties"]["command"];
    assert_eq!(command["properties"], previous["properties"]);
    assert_eq!(command["allOf"][0], previous["allOf"][0]);
    assert_eq!(command["allOf"].as_array().unwrap().len(), 2);
    let rule = &command["allOf"][1]["then"];
    assert_eq!(
        rule["required"],
        json!(["command", "clip", "offset", "limit"])
    );
    assert_eq!(rule["additionalProperties"], false);
    assert_eq!(rule["properties"].as_object().unwrap().len(), 4);
    assert_eq!(rule["properties"]["clip"]["pattern"], "^[1-9][0-9]*$");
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
        old["inputSchema"]["allOf"][0]
    );
    assert_eq!(
        tool["inputSchema"]["allOf"][1]["then"]["required"],
        json!(["document"])
    );
    assert_eq!(
        tool["inputSchema"]["allOf"][1]["then"]["properties"]["document"],
        old["inputSchema"]["properties"]["document"]["anyOf"][1]
    );
    assert!(
        command["description"]
            .as_str()
            .unwrap()
            .starts_with("old help ")
    );
    let connected = super::super::tool();
    let command = &connected["inputSchema"]["properties"]["command"];
    assert!(
        command["properties"]["command"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("inspect_clip_behaviors"))
    );
    assert!(
        command["allOf"]
            .as_array()
            .unwrap()
            .iter()
            .any(|rule| rule["if"]["properties"]["command"]["const"] == "inspect_clip_behaviors")
    );
    assert!(
        Capabilities::default()
            .commands
            .iter()
            .any(|tag| tag == "inspect_clip_behaviors")
    );
}
