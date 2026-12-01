use super::*;
use crate::automation::protocol::*;
#[test]
fn matte_from_media_wire_shared_modes_closed_schema_current_document_and_path_free_ack() {
    for mode in ["alpha", "alpha_inverted", "luma", "luma_inverted"] {
        let wire = json!({"command":"matte_from_media","clip":"18446744073709551615","media":"2","matte_mode":mode});
        let command: Command = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(command).unwrap(), wire);
    }
    let wire = json!({"command":"matte_from_media","clip":"1","media":"2","matte_mode":"luma"});
    for field in ["clip", "media"] {
        for value in [
            json!(0),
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
    }
    for value in [
        json!(null),
        json!(0),
        json!("Alpha"),
        json!("luma-inverted"),
        json!("hold"),
    ] {
        let mut bad = wire.clone();
        bad["matte_mode"] = value;
        assert!(serde_json::from_value::<Command>(bad).is_err());
    }
    for field in ["clip", "media", "matte_mode"] {
        let mut bad = wire.clone();
        bad.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Command>(bad).is_err());
    }
    for field in ["path", "grant", "video_stream", "track", "source_in"] {
        let mut bad = wire.clone();
        bad[field] = json!("1");
        assert!(serde_json::from_value::<Command>(bad).is_err());
    }
    for (clip, media) in [(0, 2), (1, 0)] {
        assert_eq!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::MatteFromMedia {
                    clip: U64(clip),
                    media: U64(media),
                    matte_mode: ClipMatteMode::Alpha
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
            .contains(&"matte_from_media".to_owned())
    );
    let outcome = Outcome::ClipMatteSet {
        document: DocumentRef {
            token: "media-matte-wire-token".into(),
            instance: U64(1),
            epoch: U64(1),
            revision: U64(2),
            focus: vec![],
        },
        clip: U64(1),
        changed: true,
    };
    let saved = serde_json::to_value(&outcome).unwrap();
    assert_eq!(saved["kind"], "clip_matte_set");
    assert_eq!(saved["clip"], "1");
    assert!(saved.get("path").is_none());
    assert_eq!(serde_json::from_value::<Outcome>(saved).unwrap(), outcome);
    let mut tool = json!({"inputSchema":{"properties":{"document":{"anyOf":[{"type":"null"},{"type":"object","old":true}]},"command":{"description":"retained","properties":{"clip":{"old":true},"media":{"old":true},"matte_mode":{"old":true}},"allOf":[{"old":true}]}},"allOf":[{"old":true}]}});
    let before = tool["inputSchema"]["properties"]["command"]["properties"].clone();
    extend(&mut tool);
    let command = &tool["inputSchema"]["properties"]["command"];
    assert_eq!(command["properties"], before);
    assert_eq!(command["allOf"][0], json!({"old":true}));
    let rule = &command["allOf"][1]["then"];
    assert_eq!(
        rule["required"],
        json!(["command", "clip", "media", "matte_mode"])
    );
    assert_eq!(rule["additionalProperties"], false);
    assert_eq!(
        rule["properties"]["matte_mode"]["enum"],
        json!(["alpha", "alpha_inverted", "luma", "luma_inverted"])
    );
    assert!(rule["properties"].get("path").is_none());
    assert_eq!(
        tool["inputSchema"]["allOf"][1]["then"]["properties"]["document"],
        json!({"type":"object","old":true})
    );
}
