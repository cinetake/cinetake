use super::*;

#[test]
fn track_camera_wire_preserves_true_false_and_old_omission_is_unavailable() {
    let legacy = json!({
        "id":"9007199254740993","track_index":"0","name":null,
        "name_truncated":false,"locked":true,"hidden":false,"muted":true,
        "clip_count":"0","gain":{"state":"finite","linear_gain":"1"}
    });
    let old: TrackInfo = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(
        old.camera_exempt, None,
        "an old reply cannot imply follow or fixed"
    );
    assert_eq!(
        serde_json::to_value(&old).unwrap(),
        legacy,
        "None remains omitted; all old fields/bytes are stable"
    );
    for value in [false, true] {
        let mut wire = legacy.clone();
        wire["camera_exempt"] = json!(value);
        let parsed: TrackInfo = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(parsed.camera_exempt, Some(value));
        assert_eq!(serde_json::to_value(&parsed).unwrap(), wire);
        let mut without_new = serde_json::to_value(&parsed).unwrap();
        without_new.as_object_mut().unwrap().remove("camera_exempt");
        assert_eq!(
            without_new, legacy,
            "adding the raw boolean changes no old field"
        );
    }
    for value in [json!("false"), json!(0), json!(1), json!([]), json!({})] {
        let mut invalid = legacy.clone();
        invalid["camera_exempt"] = value;
        assert!(serde_json::from_value::<TrackInfo>(invalid).is_err());
    }
    let mut unavailable = legacy;
    unavailable["camera_exempt"] = json!(null);
    assert_eq!(
        serde_json::from_value::<TrackInfo>(unavailable)
            .unwrap()
            .camera_exempt,
        None
    );
}
