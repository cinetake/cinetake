use super::*;
use crate::automation::protocol::ClipInfo;
use serde_json::json;

#[test]
fn clip_pose_wire_is_exact_required_bounded_and_legacy_omission_is_unavailable() {
    let legacy = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
    let old: ClipInfo = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(old.pose, None);
    assert_eq!(serde_json::to_value(old).unwrap(), legacy);
    for value in [
        0.0f32,
        -0.0,
        0.75,
        -1.25,
        450.5,
        f32::MAX,
        f32::MIN,
        f32::from_bits(1),
    ] {
        let before = value.to_bits();
        let saved = ClipPoseValue::from_saved(value).unwrap();
        assert_eq!(saved.as_str(), value.to_string());
        assert_eq!(
            serde_json::to_value(&saved).unwrap(),
            json!(value.to_string())
        );
        assert_eq!(
            serde_json::from_value::<ClipPoseValue>(json!(value.to_string())).unwrap(),
            saved
        );
        assert_eq!(value.to_bits(), before);
    }
    assert_ne!(
        ClipPoseValue::from_saved(0.0),
        ClipPoseValue::from_saved(-0.0)
    );
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let before = value.to_bits();
        assert_eq!(ClipPoseValue::from_saved(value), None);
        assert_eq!(value.to_bits(), before);
    }
    let valid = json!({"position":{"state":"constant","value":["12.5","-0"]},"scale":{"state":"custom"},"rotation":{"state":"invalid"}});
    let pose: ClipPose = serde_json::from_value(valid.clone()).unwrap();
    assert_eq!(serde_json::to_value(&pose).unwrap(), valid);
    let mut current = legacy;
    current["pose"] = valid.clone();
    assert_eq!(
        serde_json::from_value::<ClipInfo>(current).unwrap().pose,
        Some(pose)
    );
    for missing in ["position", "scale", "rotation"] {
        let mut malformed = valid.clone();
        malformed.as_object_mut().unwrap().remove(missing);
        assert!(serde_json::from_value::<ClipPose>(malformed).is_err());
    }
    for value in [
        json!([]),
        json!(["1"]),
        json!(["1", "2", "3"]),
        json!([1, "2"]),
        json!(["1", null]),
        json!(["1", "NaN"]),
    ] {
        assert!(
            serde_json::from_value::<ClipPosePosition>(json!({"state":"constant","value":value}))
                .is_err()
        );
    }
    for malformed in [
        json!({"state":"constant"}),
        json!({"state":"constant","value":0.5}),
        json!({"state":"constant","value":"1.0"}),
        json!({"state":"constant","value":"01"}),
        json!({"state":"constant","value":"inf"}),
        json!({"state":"constant","value":"0".repeat(65)}),
        json!({"state":"custom","value":"1"}),
        json!({"state":"invalid","value":"1"}),
        json!({"state":"constant","value":"1","keys":[]}),
    ] {
        assert!(serde_json::from_value::<ClipPoseScalar>(malformed).is_err());
    }
    let mut extra = valid;
    extra["world"] = json!(true);
    assert!(serde_json::from_value::<ClipPose>(extra).is_err());
}
