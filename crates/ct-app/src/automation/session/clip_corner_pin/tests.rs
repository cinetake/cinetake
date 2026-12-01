use super::*;
use ct_model::{ClipSource, Easing, Keyframe, Time, motion::CornerPin};
use serde_json::json;

#[test]
fn corner_summary_is_raw_bounded_required_and_distinguishes_absent_constant_and_custom() {
    let mut clip = Clip::new(
        Time::ZERO,
        Time::from_millis(1000),
        ClipSource::Color([1; 4]),
        Time::ZERO,
        None,
    );
    assert_eq!(
        serde_json::to_value(inspect(&clip)).unwrap(),
        json!({"state":"none"})
    );
    let mut pin = CornerPin::default();
    pin.points[0].value = [-0.0, f32::NAN];
    pin.points[1].value = [-7.0, 8.0];
    clip.transform.corner_pin = Some(pin.clone());
    let constant = serde_json::to_value(inspect(&clip)).unwrap();
    assert_eq!(constant["state"], "constant");
    assert_eq!(
        constant["corners"][0],
        json!({"base_value":["-0",null],"key_count":"0","first_key_time":null,"last_key_time":null})
    );
    assert_eq!(constant["corners"][1]["base_value"], json!(["-7", "8"]));
    pin.points[2].keyframes = vec![
        Keyframe {
            time: Time(i64::MAX),
            value: [f32::INFINITY, -9.0],
            easing: Easing::Hold,
        },
        Keyframe {
            time: Time(-13),
            value: [f32::NAN; 2],
            easing: Easing::EaseIn,
        },
    ];
    clip.transform.corner_pin = Some(pin);
    let before = format!("{:?}", clip);
    let custom = serde_json::to_value(inspect(&clip)).unwrap();
    assert_eq!(custom["state"], "custom");
    assert_eq!(custom["corners"][0], constant["corners"][0]);
    assert_eq!(
        custom["corners"][2],
        json!({"base_value":["1","1"],"key_count":"2","first_key_time":"9223372036854775807","last_key_time":"-13"})
    );
    assert_eq!(format!("{:?}", clip), before);
    for valid in [json!({"state":"none"}), constant.clone(), custom.clone()] {
        let decoded: ClipCornerPin = serde_json::from_value(valid.clone()).unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap(), valid);
        let mut extra = valid;
        extra["valid"] = json!(true);
        assert!(serde_json::from_value::<ClipCornerPin>(extra).is_err());
    }
    for field in ["base_value", "key_count", "first_key_time", "last_key_time"] {
        let mut invalid = custom.clone();
        invalid["corners"][0].as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ClipCornerPin>(invalid).is_err());
    }
    for count in [0, 3, 5] {
        let mut invalid = custom.clone();
        invalid["corners"] = json!(vec![constant["corners"][0].clone(); count]);
        assert!(serde_json::from_value::<ClipCornerPin>(invalid).is_err());
    }
    for value in [
        json!(null),
        json!([null]),
        json!([null, null, null]),
        json!(["NaN", null]),
    ] {
        let mut invalid = custom.clone();
        invalid["corners"][0]["base_value"] = value;
        assert!(serde_json::from_value::<ClipCornerPin>(invalid).is_err());
    }
}
