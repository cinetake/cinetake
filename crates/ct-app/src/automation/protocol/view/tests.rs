//! Compatibility and exact canonical raw metadata, without a time-domain policy.
use crate::automation::protocol::{Inspection, MAX_REPLY_BYTES};
use serde_json::json;

#[test]
fn inspection_view_is_optional_but_present_nested_fields_are_exact_and_required() {
    let old = json!({
        "document":{"token":"owned-fixture","instance":"1","epoch":"0","revision":"0","focus":[]},
        "name":"Fixture","dirty":false,"canvas":[32,32],
        "clip_count":"0","marker_count":"0","clips":[],"markers":[],
        "next_clip_offset":null,"next_marker_offset":null,"selected_clips":[],
        "selection_truncated":false,"scope_locked":false,"busy":false,
        "can_undo":false,"can_redo":false
    });
    let parsed: Inspection = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(parsed.view, None, "old omission is unavailable");
    assert_eq!(serde_json::to_value(parsed).unwrap(), old);
    for view in [
        json!({"playhead":"0","range":null}),
        json!({"playhead":"-9223372036854775808","range":{"start":"9223372036854775807","end":"-9223372036854775808"}}),
        json!({"playhead":"9223372036854775807","range":{"start":"0","end":"0"}}),
    ] {
        let mut wire = old.clone();
        wire["view"] = view.clone();
        let parsed: Inspection = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed.view.unwrap()).unwrap(), view);
        assert_eq!(
            serde_json::to_value(&parsed).unwrap(),
            wire,
            "no clamp, sort or inferred validity"
        );
        assert!(serde_json::to_vec(&parsed).unwrap().len() < MAX_REPLY_BYTES);
    }
    for bad in [
        json!({"range":null}),
        json!({"playhead":"0"}),
        json!({"playhead":0,"range":null}),
        json!({"playhead":null,"range":null}),
        json!({"playhead":"-0","range":null}),
        json!({"playhead":"01","range":null}),
        json!({"playhead":"+1","range":null}),
        json!({"playhead":"9223372036854775808","range":null}),
        json!({"playhead":"0","range":[]}),
        json!({"playhead":"0","range":{}}),
        json!({"playhead":"0","range":{"start":"0"}}),
        json!({"playhead":"0","range":{"end":"0"}}),
        json!({"playhead":"0","range":{"start":0,"end":"0"}}),
        json!({"playhead":"0","range":{"start":null,"end":"0"}}),
        json!({"playhead":"0","range":{"start":"0","end":"0","source":true}}),
        json!({"playhead":"0","range":null,"shown_time":"1"}),
    ] {
        let mut wire = old.clone();
        wire["view"] = bad;
        assert!(serde_json::from_value::<Inspection>(wire).is_err());
    }
    let mut unavailable = old;
    unavailable["view"] = serde_json::Value::Null;
    assert_eq!(
        serde_json::from_value::<Inspection>(unavailable)
            .unwrap()
            .view,
        None
    );
}
