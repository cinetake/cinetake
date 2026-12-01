use super::*;
use crate::automation::protocol::*;
#[test]
fn watermark_from_media_wire_closed_schema_current_document_and_path_free_ack() {
    let wire = json!({"command":"watermark_from_media","media":"18446744073709551615"});
    let command: Command = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(command).unwrap(), wire);
    for value in [
        json!(0),
        json!(null),
        json!("01"),
        json!("+1"),
        json!("-0"),
        json!("1.0"),
        json!("18446744073709551616"),
    ] {
        assert!(
            serde_json::from_value::<Command>(
                json!({"command":"watermark_from_media","media":value})
            )
            .is_err()
        );
    }
    assert!(serde_json::from_value::<Command>(json!({"command":"watermark_from_media"})).is_err());
    for field in ["path", "grant", "video_stream", "anchor"] {
        let mut bad = wire.clone();
        bad[field] = json!("1");
        assert!(serde_json::from_value::<Command>(bad).is_err());
    }
    assert_eq!(
        Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::WatermarkFromMedia { media: U64(0) }
        }
        .validate()
        .unwrap_err()
        .code,
        Code::InvalidRequest
    );
    assert!(
        Capabilities::default()
            .commands
            .contains(&"watermark_from_media".to_owned())
    );
    let outcome = Outcome::WatermarkSet {
        document: DocumentRef {
            token: "watermark-wire-token".into(),
            instance: U64(1),
            epoch: U64(1),
            revision: U64(2),
            focus: vec![],
        },
        changed: true,
    };
    let saved = serde_json::to_value(&outcome).unwrap();
    assert_eq!(saved["kind"], "watermark_set");
    assert!(saved.get("path").is_none());
    assert_eq!(serde_json::from_value::<Outcome>(saved).unwrap(), outcome);
    let mut tool = json!({"inputSchema":{"properties":{"document":{"anyOf":[{"type":"null"},{"type":"object","old":true}]},"command":{"description":"retained","properties":{"media":{"old":true},"path":{"old":true}},"allOf":[{"old":true}]}},"allOf":[{"old":true}]}});
    let before = tool["inputSchema"]["properties"]["command"]["properties"].clone();
    extend(&mut tool);
    let command = &tool["inputSchema"]["properties"]["command"];
    assert_eq!(command["properties"], before);
    assert_eq!(command["allOf"][0], json!({"old":true}));
    let rule = &command["allOf"][1]["then"];
    assert_eq!(rule["required"], json!(["command", "media"]));
    assert_eq!(rule["additionalProperties"], false);
    assert!(rule["properties"].get("path").is_none());
    assert_eq!(
        tool["inputSchema"]["allOf"][1]["then"]["properties"]["document"],
        json!({"type":"object","old":true})
    );
}
