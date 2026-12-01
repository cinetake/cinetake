use super::*;
use crate::automation::protocol::*;
#[test]
fn motion_path_wire_bounds_required_pair_easing_and_closed_schema_preserve_old_rules() {
    let point = json!({"x_millipixels":"-100000000","y_millipixels":"100000000"});
    for easing in ["linear", "ease_in", "ease_out", "ease_in_out", "hold"] {
        let wire = json!({"edit":"set_clip_motion_path","clip":"18446744073709551615",
            "points":[point.clone(),point.clone()],"easing":easing});
        let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
        assert!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::EditBatch {
                    operations: vec![edit]
                }
            }
            .validate()
            .is_ok()
        );
    }
    let wire = json!({"edit":"set_clip_motion_path","clip":"1",
        "points":[point.clone(),point.clone()],"easing":"linear"});
    for field in ["clip", "points", "easing"] {
        let mut missing = wire.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Edit>(missing).is_err());
    }
    for invalid in [
        json!(null),
        json!(0),
        json!("01"),
        json!("+1"),
        json!("-0"),
        json!("1.0"),
    ] {
        let mut bad = wire.clone();
        bad["points"][0]["x_millipixels"] = invalid;
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for bad in [
        json!({"edit":"clear_clip_motion_path","clip":"1","points":[]}),
        json!({"edit":"set_clip_motion_path","clip":"1","points":[point.clone(),point.clone()],"easing":"Linear"}),
        json!({"edit":"set_clip_motion_path","clip":"1","points":[{"x_millipixels":"0"},point.clone()],"easing":"linear"}),
        json!({"edit":"set_clip_motion_path","clip":"1","points":[{"x_millipixels":"0","y_millipixels":"0","z":"0"},point.clone()],"easing":"linear"}),
    ] {
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    for (clip, count, x) in [
        (0, 2, 0),
        (1, 0, 0),
        (1, 1, 0),
        (1, 65, 0),
        (1, 2, 100000001),
        (1, 2, -100000001),
    ] {
        let edit = Edit::SetClipMotionPath {
            clip: U64(clip),
            points: vec![
                MotionPathPoint {
                    x_millipixels: I64(x),
                    y_millipixels: I64(0)
                };
                count
            ],
            easing: TransitionEasing::Linear,
        };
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
    let clear: Edit =
        serde_json::from_value(json!({"edit":"clear_clip_motion_path","clip":"1"})).unwrap();
    assert!(matches!(clear, Edit::ClearClipMotionPath { clip: U64(1) }));
    let mut schema =
        json!({"properties":{"points":{"old":true},"easing":{"old":true}},"allOf":[{"old":true}]});
    let old = schema["properties"].clone();
    extend(&mut schema);
    assert_eq!(schema["properties"], old);
    assert_eq!(schema["allOf"][0], json!({"old":true}));
    assert_eq!(
        schema["allOf"][1]["then"]["required"],
        json!(["edit", "clip", "points", "easing"])
    );
    assert_eq!(
        schema["allOf"][1]["then"]["properties"]["points"]["minItems"],
        2
    );
    assert_eq!(
        schema["allOf"][1]["then"]["properties"]["points"]["maxItems"],
        64
    );
    assert_eq!(
        schema["allOf"][1]["then"]["properties"]["points"]["items"]["additionalProperties"],
        false
    );
    for (index, tag) in ["set_clip_motion_path", "clear_clip_motion_path"]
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
    for result in [
        EditResult::SetClipMotionPath { clip: U64(1) },
        EditResult::ClearClipMotionPath { clip: U64(1) },
    ] {
        assert_eq!(
            serde_json::from_value::<EditResult>(serde_json::to_value(&result).unwrap()).unwrap(),
            result
        );
    }
}
