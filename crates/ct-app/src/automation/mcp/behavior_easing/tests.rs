use super::*;
use crate::automation::protocol::*;

#[test]
fn behavior_easing_wire_is_required_strict_canonical_closed_and_additive() {
    for easing in ["linear", "ease_in", "ease_out", "ease_in_out", "hold"] {
        let wire = json!({"edit":"set_clip_behavior_easing","clip":"18446744073709551615","index":"18446744073709551615","easing":easing});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(edit).unwrap(), wire);
    }
    let wire = json!({"edit":"set_clip_behavior_easing","clip":"1","index":"0","easing":"linear"});
    for field in ["clip", "index", "easing"] {
        let mut bad = wire.clone();
        bad.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Edit>(bad).is_err());
        for value in [
            json!(null),
            json!(0),
            json!("01"),
            json!("+1"),
            json!("-0"),
            json!("1.0"),
        ] {
            let mut bad = wire.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
    }
    for easing in [json!("Linear"), json!({"linear":null}), json!(["hold"])] {
        let mut bad = wire.clone();
        bad["easing"] = easing;
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for extra in [
        "behavior_kind",
        "phase",
        "time",
        "duration",
        "progress",
        "amount",
    ] {
        let mut bad = wire.clone();
        bad[extra] = json!("0");
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    let operation = Edit::SetClipBehaviorEasing {
        clip: U64(0),
        index: U64(0),
        easing: TransitionEasing::Hold,
    };
    assert!(
        Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![operation]
            }
        }
        .validate()
        .is_err()
    );
    let result = EditResult::SetClipBehaviorEasing {
        clip: U64(u64::MAX),
        index: U64(u64::MAX),
    };
    assert_eq!(
        serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
        result
    );
    let mut schema = json!({"properties":{"index":{"old":true},"easing":{"old":true},"kind":{"old":true}},"allOf":[{"old":true}]});
    let before = schema.clone();
    extend(&mut schema);
    assert_eq!(schema["properties"], before["properties"]);
    assert_eq!(schema["allOf"][0], before["allOf"][0]);
    let branch = &schema["allOf"][1]["then"];
    assert_eq!(
        branch["required"],
        json!(["edit", "clip", "index", "easing"])
    );
    assert_eq!(branch["additionalProperties"], false);
    assert_eq!(
        branch["properties"]["index"],
        super::super::unsigned_schema()
    );
    assert_eq!(
        branch["properties"]["easing"]["enum"],
        json!(["linear", "ease_in", "ease_out", "ease_in_out", "hold"])
    );
    assert!(
        Capabilities::default()
            .batch_edits
            .contains(&"set_clip_behavior_easing".to_owned())
    );
}
