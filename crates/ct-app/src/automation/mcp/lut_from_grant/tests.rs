use super::*;
use crate::automation::protocol::*;
#[test]
fn lut_from_grant_wire_closed_canonical_current_document_and_optional_ready_grants() {
    let wire = json!({"command":"lut_from_grant","clip":"18446744073709551615","grant":"7"});
    let command: Command = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(command).unwrap(), wire);
    for field in ["clip", "grant"] {
        for value in [
            json!(1),
            json!(null),
            json!("01"),
            json!("+1"),
            json!("-0"),
            json!("1.0"),
            json!("18446744073709551616"),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Command>(bad).is_err());
        }
        let mut bad = wire.clone();
        bad.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Command>(bad).is_err());
    }
    for field in ["path", "strength", "media", "source", "parse"] {
        let mut bad = wire.clone();
        bad[field] = json!("1");
        assert!(serde_json::from_value::<Command>(bad).is_err());
    }
    for (clip, grant) in [(0, 7), (1, 0)] {
        assert_eq!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::LutFromGrant {
                    clip: U64(clip),
                    grant: U64(grant)
                }
            }
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidRequest
        );
    }
    assert!(
        Capabilities::default()
            .commands
            .contains(&"lut_from_grant".to_owned())
    );
    let legacy = json!({"kind":"grants","save":null,"export":null,"project":null,"media":null,"recording":null});
    let old: Outcome = serde_json::from_value(legacy.clone()).unwrap();
    assert!(matches!(old, Outcome::Grants { lut: None, .. }));
    assert_eq!(serde_json::to_value(old).unwrap(), legacy);
    let mut ready = legacy;
    ready["lut"] = json!("7");
    assert!(matches!(
        serde_json::from_value::<Outcome>(ready).unwrap(),
        Outcome::Grants {
            lut: Some(U64(7)),
            ..
        }
    ));
    let outcome = Outcome::ClipLutSet {
        document: DocumentRef {
            token: "lut-wire-token-for-test".into(),
            instance: U64(1),
            epoch: U64(1),
            revision: U64(2),
            focus: vec![],
        },
        clip: U64(1),
        changed: false,
    };
    let encoded = serde_json::to_value(&outcome).unwrap();
    assert_eq!(encoded["kind"], "clip_lut_set");
    assert!(encoded.get("path").is_none());
    assert_eq!(serde_json::from_value::<Outcome>(encoded).unwrap(), outcome);
    let mut tool = json!({"inputSchema":{"properties":{"document":{"anyOf":[{"type":"null"},{"type":"object","old":true}]},"command":{"description":"old","properties":{"grant":{"old":true}},"allOf":[{"old":true}]}},"allOf":[{"old":true}]}});
    let properties = tool["inputSchema"]["properties"]["command"]["properties"].clone();
    extend(&mut tool);
    assert_eq!(
        tool["inputSchema"]["properties"]["command"]["properties"],
        properties
    );
    let rule = &tool["inputSchema"]["properties"]["command"]["allOf"][1]["then"];
    assert_eq!(rule["required"], json!(["command", "clip", "grant"]));
    assert_eq!(rule["additionalProperties"], false);
    assert!(rule["properties"].get("path").is_none());
    assert_eq!(
        tool["inputSchema"]["allOf"][1]["then"]["properties"]["document"],
        json!({"type":"object","old":true})
    );
}
