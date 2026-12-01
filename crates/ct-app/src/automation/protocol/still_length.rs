//! Strict existing still-length wire; runtime source/headroom rules are separate.
use super::*;
use serde_json::json;

fn request(edit: Edit) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(1),
        document: None,
        command: Command::EditBatch {
            operations: vec![edit],
        },
    }
}

#[test]
fn still_length_wire_requires_positive_saved_id_and_exact_bounded_tick_input() {
    let minimum = ct_model::timeline::MIN_CLIP_DURATION.ticks();
    assert_eq!(minimum, 705600);
    for clip in [1, u64::MAX] {
        for length in [minimum, i64::MAX] {
            let wire = json!({"edit":"set_still_length","clip":clip.to_string(),"length":length.to_string()});
            let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(
                edit,
                Edit::SetStillLength {
                    clip: U64(clip),
                    length: I64(length)
                }
            );
            assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
            assert!(
                request(edit).validate().is_ok(),
                "wire bounds do not imply source or insertion admission"
            );
        }
    }
    assert_eq!(
        request(Edit::SetStillLength {
            clip: U64(0),
            length: I64(minimum)
        })
        .validate()
        .unwrap_err()
        .code,
        Code::InvalidRequest
    );
    for length in [i64::MIN, -1, 0, minimum - 1] {
        assert_eq!(
            request(Edit::SetStillLength {
                clip: U64(1),
                length: I64(length)
            })
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidEdit
        );
    }
    let wire = json!({"edit":"set_still_length","clip":"1","length":"705600"});
    for field in ["clip", "length"] {
        let mut missing = wire.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Edit>(missing).is_err());
    }
    for (field, value) in [
        ("clip", json!(1)),
        ("clip", json!("01")),
        ("clip", json!("-1")),
        ("clip", json!("18446744073709551616")),
        ("length", json!(705600)),
        ("length", json!(705600.0)),
        ("length", json!(null)),
        ("length", json!("0705600")),
        ("length", json!("+705600")),
        ("length", json!("-0")),
        ("length", json!("9223372036854775808")),
        ("fps", json!(30)),
        ("source_time", json!("0")),
        ("path", json!("generated.png")),
        ("selection", json!([])),
    ] {
        let mut bad = wire.clone();
        bad[field] = value;
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    let result = EditResult::SetStillLength {
        clip: U64(7),
        stills: vec![U64(7), U64(2), U64(u64::MAX)],
    };
    let result_wire =
        json!({"edit":"set_still_length","clip":"7","stills":["7","2","18446744073709551615"]});
    assert_eq!(serde_json::to_value(&result).unwrap(), result_wire);
    assert_eq!(
        serde_json::from_value::<EditResult>(result_wire.clone()).unwrap(),
        result
    );
    for field in ["clip", "stills"] {
        let mut missing = result_wire.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<EditResult>(missing).is_err());
    }
    for tag in [
        "set_still_length",
        "freeze_frame",
        "hold_frames",
        "trim_clip",
        "set_clip_freeze_region",
    ] {
        assert!(
            Capabilities::default()
                .batch_edits
                .iter()
                .any(|name| name == tag)
        );
    }
}
