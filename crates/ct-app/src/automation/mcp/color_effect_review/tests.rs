use super::*;
use crate::automation::protocol::*;

#[test]
fn color_effect_review_wire_is_closed_current_document_and_open_only_with_optional_ready_grants() {
    let wire = json!({"command":"review_color_effect_from_grant","clip":"18446744073709551615","grant":"7"});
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
            let mut invalid = wire.clone();
            invalid[field] = value;
            assert!(serde_json::from_value::<Command>(invalid).is_err());
        }
        let mut missing = wire.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Command>(missing).is_err());
    }
    for field in [
        "path",
        "package",
        "expression",
        "parameters",
        "preview",
        "apply",
        "changed",
        "strength",
        "media",
    ] {
        let mut extra = wire.clone();
        extra[field] = json!("1");
        assert!(serde_json::from_value::<Command>(extra).is_err());
    }
    for (clip, grant) in [(0, 7), (1, 0)] {
        assert_eq!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::ReviewColorEffectFromGrant {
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
            .iter()
            .any(|command| command == "review_color_effect_from_grant")
    );
    let legacy = json!({"kind":"grants","save":null,"export":null,"project":null,"media":null,"recording":null});
    let old: Outcome = serde_json::from_value(legacy.clone()).unwrap();
    assert!(matches!(
        old,
        Outcome::Grants {
            color_effect: None,
            lut: None,
            ..
        }
    ));
    assert_eq!(serde_json::to_value(old).unwrap(), legacy);
    let mut ready = legacy;
    ready["color_effect"] = json!("7");
    ready["lut"] = json!("9");
    assert!(matches!(
        serde_json::from_value::<Outcome>(ready).unwrap(),
        Outcome::Grants {
            color_effect: Some(U64(7)),
            lut: Some(U64(9)),
            ..
        }
    ));
    let opened = Outcome::ColorEffectReviewOpened {
        document: DocumentRef {
            token: "owned-review-wire-fixture".into(),
            instance: U64(1),
            epoch: U64(2),
            revision: U64(3),
            focus: Vec::new(),
        },
        clip: U64(4),
    };
    let encoded = serde_json::to_value(&opened).unwrap();
    assert_eq!(encoded["kind"], "color_effect_review_opened");
    assert_eq!(encoded.as_object().unwrap().len(), 3);
    for field in [
        "changed",
        "path",
        "expression",
        "parameters",
        "applied",
        "preview",
    ] {
        assert!(encoded.get(field).is_none());
    }
    assert_eq!(
        serde_json::from_value::<Outcome>(encoded.clone()).unwrap(),
        opened
    );
    for field in ["document", "clip"] {
        let mut missing = encoded.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Outcome>(missing).is_err());
    }
    let mut tool = json!({"inputSchema":{"properties":{"document":{"anyOf":[{"type":"null"},{"type":"object","old":true}]},"command":{"description":"old help","properties":{"clip":{"old":"clip"},"grant":{"old":"grant"},"operations":{"old":true}},"allOf":[{"old":"command"}]}},"allOf":[{"old":"root"}]}});
    let previous = tool.clone();
    extend(&mut tool);
    let command = &tool["inputSchema"]["properties"]["command"];
    assert_eq!(
        command["properties"],
        previous["inputSchema"]["properties"]["command"]["properties"]
    );
    assert_eq!(
        command["allOf"][0],
        previous["inputSchema"]["properties"]["command"]["allOf"][0]
    );
    let branch = &command["allOf"][1]["then"];
    assert_eq!(branch["required"], json!(["command", "clip", "grant"]));
    assert_eq!(branch["additionalProperties"], false);
    assert_eq!(branch["properties"].as_object().unwrap().len(), 3);
    for field in ["clip", "grant"] {
        assert_eq!(branch["properties"][field]["not"], json!({"const":"0"}));
    }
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
    let real = super::super::tool();
    let command = &real["inputSchema"]["properties"]["command"];
    assert!(
        command["properties"]["command"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("review_color_effect_from_grant"))
    );
    assert!(command["allOf"].as_array().unwrap().iter().any(
        |rule| rule["if"]["properties"]["command"]["const"] == "review_color_effect_from_grant"
    ));
}
