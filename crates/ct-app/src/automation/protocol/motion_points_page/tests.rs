use super::*;
use crate::automation::protocol::*;
use serde_json::json;

fn request(command: Command) -> Request {
    Request {
        version: API_VERSION,
        sequence: U64(1),
        document: None,
        command,
    }
}

#[test]
fn motion_point_page_wire_requires_closed_canonical_fields_exact_nullable_pairs_and_keeps_old_summary()
 {
    let wire = json!({"command":"inspect_clip_motion_points","clip":"18446744073709551615","offset":"18446744073709551615","limit":64});
    let command: Command = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&command).unwrap(), wire);
    assert!(request(command).validate().is_ok());
    for field in ["clip", "offset", "limit"] {
        let mut missing = wire.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Command>(missing).is_err());
    }
    for (field, value) in [
        ("clip", json!(0)),
        ("clip", json!("01")),
        ("offset", json!(0)),
        ("offset", json!("-1")),
        ("offset", json!("00")),
        ("offset", json!("18446744073709551616")),
        ("limit", json!(1.0)),
        ("limit", json!("1")),
        ("index", json!("0")),
        ("target", json!({"kind":"motion_path"})),
    ] {
        let mut invalid = wire.clone();
        invalid[field] = value;
        assert!(serde_json::from_value::<Command>(invalid).is_err());
    }
    for (field, value) in [
        ("clip", json!("0")),
        ("limit", json!(0)),
        ("limit", json!(65)),
    ] {
        let mut invalid = wire.clone();
        invalid[field] = value;
        assert_eq!(
            request(serde_json::from_value(invalid).unwrap())
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidRequest
        );
    }
    let row = json!({"index":"64","point":["-0",null]});
    let inspection = json!({"document":{"token":"owned-motion-point-page","instance":"1","epoch":"2","revision":"3","focus":[]},"clip":"4","total_count":"137","points":[row],"next_offset":null});
    let decoded: ClipMotionPointsInspection = serde_json::from_value(inspection.clone()).unwrap();
    let outcome = Outcome::ClipMotionPointsInfo {
        inspection: decoded,
    };
    let encoded = serde_json::to_value(&outcome).unwrap();
    assert_eq!(
        encoded,
        json!({"kind":"clip_motion_points_info","inspection":inspection})
    );
    assert_eq!(serde_json::from_value::<Outcome>(encoded).unwrap(), outcome);
    for field in inspection.as_object().unwrap().keys() {
        let mut missing = inspection.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ClipMotionPointsInspection>(missing).is_err());
    }
    for field in ["index", "point"] {
        let mut missing = row.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ClipMotionPointInfo>(missing).is_err());
    }
    for pair in [
        json!(null),
        json!([]),
        json!([null]),
        json!([null, null, null]),
        json!([0, null]),
        json!(["1.0", null]),
        json!(["NaN", null]),
        json!({"x":"0","y":"0"}),
    ] {
        let mut invalid = row.clone();
        invalid["point"] = pair;
        assert!(serde_json::from_value::<ClipMotionPointInfo>(invalid).is_err());
    }
    let mut extra = row;
    extra["value"] = json!(["0", "0"]);
    assert!(serde_json::from_value::<ClipMotionPointInfo>(extra).is_err());
    let mut extra = inspection;
    extra["progress"] = json!({});
    assert!(serde_json::from_value::<ClipMotionPointsInspection>(extra).is_err());
    let old = json!({"state":"saved","point_count":"137","points":[["-0",null]],"points_truncated":true,"progress":{"value":null,"key_count":"3","keys":[],"keys_truncated":true}});
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<ClipMotionPathInfo>(old.clone()).unwrap())
            .unwrap(),
        old
    );
}
