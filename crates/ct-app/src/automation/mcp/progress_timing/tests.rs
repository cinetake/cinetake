use super::*;
use crate::automation::protocol::*;

#[test]
fn timing_wire_has_required_canonical_closed_fields_and_exact_service_bounds() {
    let behavior = json!({"edit":"set_clip_behavior_timing","clip":"18446744073709551615","index":"18446744073709551615","start":"-2540160000000","duration":"705600"});
    let path =
        json!({"edit":"set_clip_motion_path_duration","clip":"1","duration":"2540160000000"});
    for wire in [behavior.clone(), path.clone()] {
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(edit).unwrap(), wire);
        for field in wire
            .as_object()
            .unwrap()
            .keys()
            .filter(|field| field.as_str() != "edit")
        {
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
        let mut extra = wire.clone();
        extra["easing"] = json!("hold");
        assert!(serde_json::from_value::<Edit>(extra).is_err());
    }
    let validate = |wire: Value| {
        let edit: Edit = serde_json::from_value(wire).unwrap();
        Request {
            version: API_VERSION,
            sequence: U64(1),
            document: None,
            command: Command::EditBatch {
                operations: vec![edit],
            },
        }
        .validate()
    };
    for start in [-MAX_PROGRESS_DURATION_TICKS, 0, MAX_PROGRESS_DURATION_TICKS] {
        for duration in [MIN_PROGRESS_DURATION_TICKS, MAX_PROGRESS_DURATION_TICKS] {
            let mut wire = behavior.clone();
            wire["start"] = json!(start.to_string());
            wire["duration"] = json!(duration.to_string());
            assert!(validate(wire).is_ok());
        }
    }
    for (field, value) in [
        ("clip", 0),
        ("start", -MAX_PROGRESS_DURATION_TICKS - 1),
        ("start", MAX_PROGRESS_DURATION_TICKS + 1),
        ("duration", MIN_PROGRESS_DURATION_TICKS - 1),
        ("duration", MAX_PROGRESS_DURATION_TICKS + 1),
        ("duration", -1),
    ] {
        let mut wire = behavior.clone();
        wire[field] = json!(value.to_string());
        assert!(validate(wire).is_err());
    }
    for duration in [
        0,
        MIN_PROGRESS_DURATION_TICKS - 1,
        MAX_PROGRESS_DURATION_TICKS + 1,
    ] {
        let mut wire = path.clone();
        wire["duration"] = json!(duration.to_string());
        assert!(validate(wire).is_err());
    }
    for result in [
        EditResult::SetClipBehaviorTiming {
            clip: U64(u64::MAX),
            index: U64(35),
        },
        EditResult::SetClipMotionPathDuration { clip: U64(1) },
    ] {
        assert_eq!(
            serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
            result
        );
    }
    let mut schema = json!({"properties":{"start":{"old":true},"duration":{"old":true},"index":{"old":true}},"allOf":[{"old":true}]});
    let before = schema.clone();
    extend(&mut schema);
    assert_eq!(schema["properties"], before["properties"]);
    assert_eq!(schema["allOf"][0], before["allOf"][0]);
    assert_eq!(
        schema["allOf"][1]["then"]["required"],
        json!(["edit", "clip", "index", "start", "duration"])
    );
    assert_eq!(
        schema["allOf"][2]["then"]["required"],
        json!(["edit", "clip", "duration"])
    );
    for (index, tag) in ["set_clip_behavior_timing", "set_clip_motion_path_duration"]
        .into_iter()
        .enumerate()
    {
        assert_eq!(
            schema["allOf"][index + 1]["then"]["additionalProperties"],
            false
        );
        assert!(
            Capabilities::default()
                .batch_edits
                .contains(&tag.to_owned())
        );
    }
}
