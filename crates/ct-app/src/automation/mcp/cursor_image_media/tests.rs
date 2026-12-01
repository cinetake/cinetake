use super::*;
use crate::automation::protocol::*;
#[test]
fn cursor_image_from_media_wire_closed_canonical_nonnull_ref_and_path_free_result() {
    let wire =
        json!({"command":"cursor_image_from_media","clip":"18446744073709551615","media":"2"});
    let command: Command = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(command).unwrap(), wire);
    for field in ["clip", "media"] {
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
    for field in ["path", "grant", "hotspot", "video_stream", "selection"] {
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
                command: Command::CursorImageFromMedia {
                    clip: U64(clip),
                    media: U64(media)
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
            .contains(&"cursor_image_from_media".to_owned())
    );
    let outcome = Outcome::ClipCursorImageSet {
        document: DocumentRef {
            token: "cursor-image-wire-test".into(),
            instance: U64(1),
            epoch: U64(1),
            revision: U64(2),
            focus: vec![],
        },
        clip: U64(1),
        changed: true,
    };
    let saved = serde_json::to_value(&outcome).unwrap();
    assert_eq!(saved["kind"], "clip_cursor_image_set");
    assert!(saved.get("path").is_none());
    assert!(saved.get("hotspot").is_none());
    assert_eq!(serde_json::from_value::<Outcome>(saved).unwrap(), outcome);
    let mut tool = json!({"inputSchema":{"properties":{"document":{"anyOf":[{"type":"null"},{"type":"object","old":true}]},"command":{"description":"retained","properties":{"media":{"old":true},"clip":{"old":true}},"allOf":[{"old":true}]}},"allOf":[{"old":true}]}});
    let properties = tool["inputSchema"]["properties"]["command"]["properties"].clone();
    extend(&mut tool);
    assert_eq!(
        tool["inputSchema"]["properties"]["command"]["properties"],
        properties
    );
    assert_eq!(
        tool["inputSchema"]["properties"]["command"]["allOf"][0],
        json!({"old":true})
    );
    let rule = &tool["inputSchema"]["properties"]["command"]["allOf"][1]["then"];
    assert_eq!(rule["required"], json!(["command", "clip", "media"]));
    assert_eq!(rule["additionalProperties"], false);
    assert_eq!(
        tool["inputSchema"]["allOf"][1]["then"]["properties"]["document"],
        json!({"type":"object","old":true})
    );
}
