use super::*;
use crate::automation::protocol::*;
#[test]
fn explicit_project_format_wire_bounds_required_fields_and_closed_schema() {
    let wire = json!({"edit":"set_project_format","canvas":[96,64],"frame_rate_num":60000,"frame_rate_den":2002});
    let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(edit).unwrap(), wire);
    for field in ["canvas", "frame_rate_num", "frame_rate_den"] {
        let mut bad = wire.clone();
        bad.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for field in ["frame_rate_num", "frame_rate_den"] {
        for value in [
            json!(null),
            json!("30"),
            json!(1.0),
            json!(-1),
            json!(4294967296_u64),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
    }
    for value in [
        json!(null),
        json!([64]),
        json!([64, 48, 1]),
        json!([64.0, 48]),
        json!(["64", 48]),
        json!([-1, 48]),
    ] {
        let mut bad = wire.clone();
        bad["canvas"] = value;
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    let mut bad = wire.clone();
    bad["clip"] = json!("1");
    assert!(serde_json::from_value::<Edit>(bad).is_err());
    for (canvas, num, den) in [
        ([1, 48], 30, 1),
        ([8192, 8192], 30, 1),
        ([64, 48], 1, 2),
        ([64, 48], 241, 1),
        ([64, 48], 1000001, 1000001),
    ] {
        assert_eq!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::EditBatch {
                    operations: vec![Edit::SetProjectFormat {
                        canvas,
                        frame_rate_num: num,
                        frame_rate_den: den
                    }]
                }
            }
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidEdit
        );
    }
    assert_eq!(
        serde_json::to_value(EditResult::SetProjectFormat {}).unwrap(),
        json!({"edit":"set_project_format"})
    );
    assert!(
        Capabilities::default()
            .batch_edits
            .contains(&"set_project_format".to_owned())
    );
    let mut schema =
        json!({"properties":{"canvas":{"old":true},"time":{"old":true}},"allOf":[{"old":true}]});
    let before = schema["properties"].clone();
    extend(&mut schema);
    assert_eq!(schema["properties"], before);
    assert_eq!(schema["allOf"][0], json!({"old":true}));
    let rule = &schema["allOf"][1]["then"];
    assert_eq!(
        rule["required"],
        json!(["edit", "canvas", "frame_rate_num", "frame_rate_den"])
    );
    assert_eq!(rule["additionalProperties"], false);
    assert_eq!(rule["properties"]["canvas"]["maxItems"], 2);
    assert_eq!(rule["properties"]["canvas"]["items"]["maximum"], 8192);
    assert_eq!(rule["properties"]["frame_rate_den"]["maximum"], 1000000);
}
