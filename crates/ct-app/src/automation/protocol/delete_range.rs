//! Strict delete-range wire and catalogue, without pretending wire admission is runtime safety.
use super::*;
use serde_json::json;
fn req(edit: Edit) -> Request {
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
fn delete_range_wire_requires_exact_ticks_boolean_members_and_preserves_bounds() {
    let wire = json!({"edit":"delete_range","start":"0","end":"1","ripple":false});
    let edit: Edit = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&edit).unwrap(), wire);
    assert!(
        req(edit).validate().is_ok(),
        "sub-ms ranges are subject to retained-fragment admission, not blanket clamping"
    );
    for invalid in [
        json!({"edit":"delete_range","start":"0","end":"1"}),
        json!({"edit":"delete_range","start":0,"end":"1","ripple":false}),
        json!({"edit":"delete_range","start":"00","end":"1","ripple":false}),
        json!({"edit":"delete_range","start":"0","end":"1","ripple":"true"}),
        json!({"edit":"delete_range","start":"0","end":"1","ripple":true,"tracks":[]}),
        json!({"edit":"delete_range","start":"0","end":"9223372036854775808","ripple":true}),
    ] {
        assert!(serde_json::from_value::<Edit>(invalid).is_err());
    }
    for (start, end) in [(-1, 2), (0, 0), (2, 1)] {
        assert_eq!(
            req(Edit::DeleteRange {
                start: I64(start),
                end: I64(end),
                ripple: true
            })
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidEdit
        );
    }
    assert!(
        Capabilities::default()
            .batch_edits
            .iter()
            .any(|edit| edit == "delete_range")
    );
}
