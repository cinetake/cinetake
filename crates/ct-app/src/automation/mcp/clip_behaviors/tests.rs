use super::*;
use crate::automation::protocol::*;

#[test]
fn behavior_preset_wire_strict_lowercase_required_fields_and_additive_closed_schema() {
    for kind in ["fade", "pop", "slide", "typewriter", "pulse", "shake"] {
        for phase in ["entry", "during", "exit"] {
            let wire = json!({"edit":"add_clip_behavior","clip":"18446744073709551615","behavior_kind":kind,"behavior_phase":phase});
            let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(edit).unwrap(), wire);
        }
    }
    let valid = json!({"edit":"add_clip_behavior","clip":"1","behavior_kind":"fade","behavior_phase":"entry"});
    for field in ["clip", "behavior_kind", "behavior_phase"] {
        let mut bad = valid.clone();
        bad.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Edit>(bad).is_err());
        for value in [
            json!(null),
            json!(0),
            json!({"fade":null}),
            json!("Entry"),
            json!("unknown"),
        ] {
            let mut bad = valid.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
    }
    for extra in ["kind", "phase", "index", "amount", "cycles", "progress"] {
        let mut bad = valid.clone();
        bad[extra] = json!("fade");
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    let remove = json!({"edit":"remove_clip_behavior","clip":"1","index":"18446744073709551615"});
    let parsed: Edit = serde_json::from_value(remove.clone()).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), remove);
    for field in ["clip", "index"] {
        for value in [
            json!(0),
            json!(null),
            json!("-1"),
            json!("-0"),
            json!("+1"),
            json!("01"),
            json!("1.0"),
            json!("18446744073709551616"),
        ] {
            let mut bad = remove.clone();
            bad[field] = value;
            assert!(serde_json::from_value::<Edit>(bad).is_err());
        }
        let mut bad = remove.clone();
        bad.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for operation in [
        Edit::AddClipBehavior {
            clip: U64(0),
            behavior_kind: ClipBehaviorKind::Fade,
            behavior_phase: ClipBehaviorPhase::Entry,
        },
        Edit::RemoveClipBehavior {
            clip: U64(0),
            index: U64(0),
        },
    ] {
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
    }
    for result in [
        EditResult::AddClipBehavior {
            clip: U64(u64::MAX),
            index: U64(31),
        },
        EditResult::RemoveClipBehavior {
            clip: U64(1),
            index: U64(u64::MAX),
        },
    ] {
        assert_eq!(
            serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
            result
        );
    }
    let mut schema = json!({"properties":{"kind":{"type":"string","enum":["laptop","gradient"]},"phase":{"old":true},"index":{"old":true}},"allOf":[{"old":true}]});
    let old = schema.clone();
    extend(&mut schema);
    assert_eq!(schema["properties"], old["properties"]);
    assert_eq!(schema["allOf"][0], old["allOf"][0]);
    assert_eq!(
        schema["allOf"][1]["then"]["required"],
        json!(["edit", "clip", "behavior_kind", "behavior_phase"])
    );
    assert_eq!(
        schema["allOf"][2]["then"]["required"],
        json!(["edit", "clip", "index"])
    );
    for branch in &schema["allOf"].as_array().unwrap()[1..] {
        assert_eq!(branch["then"]["additionalProperties"], false);
    }
    assert_eq!(
        schema["allOf"][1]["then"]["properties"]["behavior_kind"]["enum"],
        json!(["fade", "pop", "slide", "typewriter", "pulse", "shake"])
    );
    assert_eq!(
        schema["allOf"][1]["then"]["properties"]["behavior_phase"]["enum"],
        json!(["entry", "during", "exit"])
    );
    for tag in ["add_clip_behavior", "remove_clip_behavior"] {
        assert!(
            Capabilities::default()
                .batch_edits
                .contains(&tag.to_owned())
        );
    }
    let tool = super::super::tool();
    assert_eq!(
        tool["inputSchema"]["properties"]["command"]["properties"]["operations"]["items"]["properties"]
            ["kind"]["enum"],
        json!([
            "laptop", "monitor", "phone", "tablet", "browser", "gradient", "radial", "flow",
            "waves", "stripes", "bokeh"
        ])
    );
}
