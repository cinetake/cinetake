use super::*;
use crate::automation::protocol::*;
#[test]
fn timed_layout_detach_wire_is_explicit_closed_canonical_and_pair_result_only() {
    let wire = json!({"edit":"detach_timed_layout","screen":"18446744073709551615","camera":"2"});
    let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
    for field in ["screen", "camera"] {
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
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        let mut bad = wire.clone();
        bad.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for field in ["clip", "clips", "path", "role", "sequence", "detach_keys"] {
        let mut bad = wire.clone();
        bad[field] = json!("1");
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for (screen, camera) in [(0, 2), (1, 0), (1, 1)] {
        assert_eq!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::EditBatch {
                    operations: vec![Edit::DetachTimedLayout {
                        screen: U64(screen),
                        camera: U64(camera)
                    }]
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
            .batch_edits
            .contains(&"detach_timed_layout".to_owned())
    );
    let result = EditResult::DetachTimedLayout {
        screen: U64(1),
        camera: U64(2),
    };
    let value = serde_json::to_value(&result).unwrap();
    assert_eq!(
        value,
        json!({"edit":"detach_timed_layout","screen":"1","camera":"2"})
    );
    assert_eq!(serde_json::from_value::<EditResult>(value).unwrap(), result);
    let mut schema =
        json!({"properties":{"screen":{"old":true},"camera":{"old":true}},"allOf":[{"old":true}]});
    let properties = schema["properties"].clone();
    extend(&mut schema);
    assert_eq!(schema["properties"], properties);
    assert_eq!(schema["allOf"][0], json!({"old":true}));
    let rule = &schema["allOf"][1]["then"];
    assert_eq!(rule["required"], json!(["edit", "screen", "camera"]));
    assert_eq!(rule["additionalProperties"], false);
    assert_eq!(rule["properties"]["screen"]["not"], json!({"const":"0"}));
    assert_eq!(rule["properties"]["camera"]["not"], json!({"const":"0"}));
}
