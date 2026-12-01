use super::*;
use crate::automation::protocol::ClipInfo;
use serde_json::json;

#[test]
fn clip_opacity_wire_is_bounded_exact_and_old_missing_state_is_unavailable() {
    let legacy = json!({"id":"1","track":"1","track_index":"0","locked":false,"name":null,"name_truncated":false,"start":"0","duration":"705600000"});
    let old: ClipInfo = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(old.opacity, None);
    assert_eq!(serde_json::to_value(old).unwrap(), legacy);
    for value in [
        0.0f32,
        -0.0,
        0.75,
        1.0,
        -1.25,
        2.5,
        f32::MAX,
        f32::MIN,
        f32::from_bits(1),
    ] {
        let bits = value.to_bits();
        let opacity = ClipOpacity::from_saved_constant(value);
        let ClipOpacity::Constant { value: saved } = &opacity else {
            panic!("every finite constant is raw readback")
        };
        assert_eq!(saved.as_str(), value.to_string());
        let wire = json!({"state":"constant","value":value.to_string()});
        assert_eq!(serde_json::to_value(&opacity).unwrap(), wire);
        assert_eq!(
            serde_json::from_value::<ClipOpacity>(wire.clone()).unwrap(),
            opacity
        );
        let mut row = legacy.clone();
        row["opacity"] = wire;
        assert_eq!(
            serde_json::from_value::<ClipInfo>(row).unwrap().opacity,
            Some(opacity)
        );
        assert_eq!(value.to_bits(), bits);
    }
    assert_ne!(
        ClipOpacity::from_saved_constant(0.0),
        ClipOpacity::from_saved_constant(-0.0)
    );
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let bits = value.to_bits();
        assert_eq!(
            ClipOpacity::from_saved_constant(value),
            ClipOpacity::Invalid {}
        );
        assert_eq!(value.to_bits(), bits);
    }
    for value in [ClipOpacity::Custom {}, ClipOpacity::Invalid {}] {
        let wire = serde_json::to_value(&value).unwrap();
        assert_eq!(wire.as_object().unwrap().len(), 1);
        assert_eq!(serde_json::from_value::<ClipOpacity>(wire).unwrap(), value);
    }
    for malformed in [
        json!({"state":"constant"}),
        json!({"state":"constant","value":0.5}),
        json!({"state":"constant","value":null}),
        json!({"state":"constant","value":"1.0"}),
        json!({"state":"constant","value":"01"}),
        json!({"state":"constant","value":"NaN"}),
        json!({"state":"constant","value":"inf"}),
        json!({"state":"constant","value":"0".repeat(65)}),
        json!({"state":"custom","value":"1"}),
        json!({"state":"invalid","value":"1"}),
        json!({"state":"animated","value":"1"}),
        json!({"state":"constant","value":"1","keys":[]}),
    ] {
        assert!(serde_json::from_value::<ClipOpacity>(malformed).is_err());
    }
}
