use super::*;
use crate::automation::protocol::*;
use serde_json::json;
#[test]
fn corner_page_wire_domains_exact_pairs_required_nullable_next_and_outcome_roundtrip() {
    let valid = json!({"command":"inspect_clip_corner_keys","clip":"18446744073709551615","corner_index":"3","offset":"18446744073709551615","limit":64});
    let command: Command = serde_json::from_value(valid.clone()).unwrap();
    assert_eq!(serde_json::to_value(command).unwrap(), valid);
    for field in ["clip", "corner_index", "offset", "limit"] {
        let mut missing = valid.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Command>(missing).is_err());
    }
    for field in ["clip", "corner_index", "offset"] {
        for invalid in [
            json!(0),
            json!(null),
            json!("01"),
            json!("+1"),
            json!("-0"),
            json!("1.0"),
            json!("18446744073709551616"),
        ] {
            let mut bad = valid.clone();
            bad[field] = invalid;
            assert!(serde_json::from_value::<Command>(bad).is_err());
        }
    }
    for invalid in [json!(null), json!("1"), json!(1.0), json!(true)] {
        let mut bad = valid.clone();
        bad["limit"] = invalid;
        assert!(serde_json::from_value::<Command>(bad).is_err());
    }
    for field in ["animation_channel", "channel", "time"] {
        let mut bad = valid.clone();
        bad[field] = json!("position");
        assert!(serde_json::from_value::<Command>(bad).is_err());
    }
    for (clip, index, limit) in [
        (0, 0, 1),
        (1, 4, 1),
        (1, u64::MAX, 1),
        (1, 0, 0),
        (1, 3, 65),
    ] {
        assert_eq!(
            Request {
                version: API_VERSION,
                sequence: U64(1),
                document: None,
                command: Command::InspectClipCornerKeys {
                    clip: U64(clip),
                    corner_index: U64(index),
                    offset: U64(0),
                    limit
                }
            }
            .validate()
            .unwrap_err()
            .code,
            Code::InvalidRequest
        );
    }
    let info = json!({"document":{"token":"corner-page-token-123456","instance":"1","epoch":"2","revision":"3","focus":[]},
        "clip":"4","corner_index":"2","key_count":"1","base_value":["-0",null],
        "keys":[{"time":"-9223372036854775808","value":[null,"-7.25"],"easing":"hold"}],"next_offset":null});
    let inspection: ClipCornerKeysInspection = serde_json::from_value(info.clone()).unwrap();
    let outcome = Outcome::ClipCornerKeysInfo { inspection };
    let wire = serde_json::to_value(&outcome).unwrap();
    assert_eq!(
        wire,
        json!({"kind":"clip_corner_keys_info","inspection":info})
    );
    assert_eq!(serde_json::from_value::<Outcome>(wire).unwrap(), outcome);
    for field in info.as_object().unwrap().keys() {
        let mut missing = info.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ClipCornerKeysInspection>(missing).is_err());
    }
    for field in ["time", "value", "easing"] {
        let mut missing = info["keys"][0].clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ClipCornerKeyInfo>(missing).is_err());
    }
    for bad in [
        json!(null),
        json!([null]),
        json!([null, null, null]),
        json!(["NaN", "0"]),
        json!(["1.0", "0"]),
        json!([0, "0"]),
    ] {
        let mut wire = info.clone();
        wire["base_value"] = bad.clone();
        assert!(serde_json::from_value::<ClipCornerKeysInspection>(wire).is_err());
        let mut wire = info.clone();
        wire["keys"][0]["value"] = bad;
        assert!(serde_json::from_value::<ClipCornerKeysInspection>(wire).is_err());
    }
    assert!(
        Capabilities::default()
            .commands
            .contains(&"inspect_clip_corner_keys".to_owned())
    );
}
