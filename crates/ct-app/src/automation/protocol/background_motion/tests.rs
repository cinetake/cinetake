use super::*;
use crate::automation::protocol::*;
use ct_model::{Background, ClipSource};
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
fn background_motion_wire_requires_complete_bounded_slot_and_raw_summary_is_not_ui_admission() {
    let old = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
    let summary: ClipInfo = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(summary.background_motion, None);
    assert_eq!(serde_json::to_value(summary).unwrap(), old);
    let raw = json!({"state":"saved","speed":"7.5","scale":"-2","angle":"-0"});
    let source = ClipSource::Background(Background {
        speed: 7.5,
        scale: -2.0,
        angle: -0.0,
        ..Background::default()
    });
    assert_eq!(
        serde_json::to_value(ClipBackgroundMotion::from_saved(&source)).unwrap(),
        raw
    );
    let source = ClipSource::Background(Background {
        speed: f32::NAN,
        scale: f32::INFINITY,
        angle: -0.0,
        ..Background::default()
    });
    assert_eq!(
        serde_json::to_value(ClipBackgroundMotion::from_saved(&source)).unwrap(),
        json!({"state":"saved","speed":null,"scale":null,"angle":"-0"})
    );
    assert_eq!(
        ClipBackgroundMotion::from_saved(&ClipSource::Color([1, 2, 3, 4])),
        ClipBackgroundMotion::None {}
    );
    for field in ["speed", "scale", "angle"] {
        let mut missing = raw.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ClipBackgroundMotion>(missing).is_err());
        let mut bad = raw.clone();
        bad[field] = json!("NaN");
        assert!(serde_json::from_value::<ClipBackgroundMotion>(bad).is_err());
    }
    assert!(
        serde_json::from_value::<ClipBackgroundMotion>(json!({"state":"none","speed":null}))
            .is_err()
    );
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<ClipBackgroundMotion>(raw.clone()).unwrap())
            .unwrap(),
        raw
    );
    let wire = json!({"edit":"set_background_motion","clip":"1","motion_speed_ppm":"0","scale_ppm":"250000","angle_millidegrees":"0"});
    for (speed, scale, angle) in [("0", "250000", "0"), ("3000000", "4000000", "360000")] {
        let mut value = wire.clone();
        value["motion_speed_ppm"] = json!(speed);
        value["scale_ppm"] = json!(scale);
        value["angle_millidegrees"] = json!(angle);
        let edit: Edit = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(&edit).unwrap(), value);
        assert!(request(edit).validate().is_ok());
    }
    for (field, value) in [
        ("motion_speed_ppm", "3000001"),
        ("scale_ppm", "249999"),
        ("scale_ppm", "4000001"),
        ("angle_millidegrees", "360001"),
    ] {
        let mut bad = wire.clone();
        bad[field] = json!(value);
        assert_eq!(
            request(serde_json::from_value(bad).unwrap())
                .validate()
                .unwrap_err()
                .code,
            Code::InvalidEdit
        );
    }
    for field in [
        "clip",
        "motion_speed_ppm",
        "scale_ppm",
        "angle_millidegrees",
    ] {
        let mut missing = wire.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Edit>(missing).is_err());
    }
    for value in [
        json!(0),
        json!("00"),
        json!("-1"),
        json!("0.0"),
        json!("1e0"),
        json!("18446744073709551616"),
    ] {
        let mut bad = wire.clone();
        bad["motion_speed_ppm"] = value;
        assert!(serde_json::from_value::<Edit>(bad).is_err());
    }
    let mut bad = wire.clone();
    bad["extra"] = json!(true);
    assert!(serde_json::from_value::<Edit>(bad).is_err());
    let mut old_field = wire.clone();
    let object = old_field.as_object_mut().unwrap();
    let value = object.remove("motion_speed_ppm").unwrap();
    object.insert("speed_ppm".into(), value);
    assert!(
        serde_json::from_value::<Edit>(old_field).is_err(),
        "new background operation cannot reuse the established clip-speed field"
    );
    let mut zero = wire;
    zero["clip"] = json!("0");
    assert_eq!(
        request(serde_json::from_value(zero).unwrap())
            .validate()
            .unwrap_err()
            .code,
        Code::InvalidRequest
    );
}
