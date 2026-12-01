use super::*;
use crate::automation::protocol::*;
#[test]
fn motion_point_wire_bounds_required_fields_results_and_closed_local_schemas() {
    for tag in [
        "set_clip_motion_point",
        "insert_clip_motion_point",
        "remove_clip_motion_point",
    ] {
        let mut wire =
            json!({"edit":tag,"clip":"18446744073709551615","index":"18446744073709551615"});
        if tag != "remove_clip_motion_point" {
            wire["x_millipixels"] = json!("-100000000");
            wire["y_millipixels"] = json!("100000000");
        }
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(edit).unwrap(), wire);
        for field in wire.as_object().unwrap().keys() {
            let mut bad = wire.clone();
            bad.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        for field in ["x_millipixels", "y_millipixels"] {
            if wire.get(field).is_some() {
                for value in [
                    json!(0),
                    json!(null),
                    json!("01"),
                    json!("-0"),
                    json!("+1"),
                    json!("1.0"),
                ] {
                    let mut bad = wire.clone();
                    bad[field] = value;
                    assert!(serde_json::from_value::<Edit>(bad).is_err());
                }
            }
        }
        for field in ["clip", "index"] {
            for value in [
                json!(0),
                json!(null),
                json!("01"),
                json!("-0"),
                json!("+1"),
                json!("18446744073709551616"),
            ] {
                let mut bad = wire.clone();
                bad[field] = value;
                assert!(serde_json::from_value::<Edit>(bad).is_err());
            }
        }
        let mut bad = wire.clone();
        bad["easing"] = json!("linear");
        assert!(serde_json::from_value::<Edit>(bad).is_err());
        assert!(
            Capabilities::default()
                .batch_edits
                .contains(&tag.to_owned())
        );
    }
    for edit in [
        Edit::SetClipMotionPoint {
            clip: U64(0),
            index: U64(0),
            x_millipixels: I64(0),
            y_millipixels: I64(0),
        },
        Edit::InsertClipMotionPoint {
            clip: U64(1),
            index: U64(0),
            x_millipixels: I64(100000001),
            y_millipixels: I64(0),
        },
        Edit::RemoveClipMotionPoint {
            clip: U64(0),
            index: U64(0),
        },
    ] {
        assert_eq!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::EditBatch {
                    operations: vec![edit]
                }
            }
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidEdit
        );
    }
    let mut schema = json!({"properties":{"index":{"old":true},"x_millipixels":{"old":true},"time":{"old":true}},"allOf":[{"old":true}]});
    let before = schema["properties"].clone();
    extend(&mut schema);
    assert_eq!(schema["properties"], before);
    assert_eq!(schema["allOf"][0], json!({"old":true}));
    for index in 1..=3 {
        assert_eq!(
            schema["allOf"][index]["then"]["additionalProperties"],
            false
        );
    }
    assert_eq!(
        schema["allOf"][1]["then"]["required"],
        json!(["edit", "clip", "index", "x_millipixels", "y_millipixels"])
    );
    assert_eq!(
        schema["allOf"][3]["then"]["required"],
        json!(["edit", "clip", "index"])
    );
    for result in [
        EditResult::SetClipMotionPoint {
            clip: U64(1),
            index: U64(2),
        },
        EditResult::InsertClipMotionPoint {
            clip: U64(1),
            index: U64(2),
        },
        EditResult::RemoveClipMotionPoint {
            clip: U64(1),
            index: U64(2),
        },
    ] {
        assert_eq!(
            serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
            result
        );
    }
}
