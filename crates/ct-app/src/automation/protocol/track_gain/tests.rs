use super::*;
use crate::automation::protocol::TrackInfo;
use serde_json::json;

#[test]
fn track_gain_wire_preserves_saved_f32_text_and_older_missing_field_is_unavailable() {
    let legacy = json!({
        "id":"18446744073709551615", "track_index":"0", "name":null,
        "name_truncated":false, "locked":true, "hidden":false,
        "muted":true, "clip_count":"0"
    });
    let old: TrackInfo = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(old.gain, None);
    assert_eq!(serde_json::to_value(old).unwrap(), legacy);
    for value in [
        0.0_f32,
        -0.0,
        1.0,
        0.75,
        -1.25,
        f32::MAX,
        f32::MIN,
        f32::MIN_POSITIVE,
        f32::from_bits(1),
        -f32::from_bits(1),
    ] {
        let before = value.to_bits();
        let gain = TrackGain::from_saved(value);
        let TrackGain::Finite { linear_gain } = &gain else {
            panic!("any saved finite value must be literal readback");
        };
        assert_eq!(linear_gain.as_str(), value.to_string());
        let wire = serde_json::to_value(&gain).unwrap();
        assert_eq!(
            wire,
            json!({"state":"finite","linear_gain":value.to_string()})
        );
        assert_eq!(serde_json::from_value::<TrackGain>(wire).unwrap(), gain);
        assert_eq!(value.to_bits(), before);
    }
    assert_ne!(TrackGain::from_saved(0.0), TrackGain::from_saved(-0.0));
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let bits = value.to_bits();
        let gain = TrackGain::from_saved(value);
        assert_eq!(
            serde_json::to_value(&gain).unwrap(),
            json!({"state":"invalid"})
        );
        assert_eq!(
            serde_json::from_value::<TrackGain>(json!({"state":"invalid"})).unwrap(),
            gain
        );
        assert_eq!(value.to_bits(), bits);
    }
    for malformed in [
        json!({"state":"finite"}),
        json!({"state":"finite","linear_gain":1.0}),
        json!({"state":"finite","linear_gain":null}),
        json!({"state":"finite","linear_gain":"1","db":"0"}),
        json!({"state":"invalid","linear_gain":"1"}),
        json!({"state":"unknown"}),
    ] {
        assert!(serde_json::from_value::<TrackGain>(malformed).is_err());
    }
    for text in [
        "", "+1", "01", "1.0", "1e0", "-0.0", "NaN", "inf", "-inf", " 1",
    ] {
        assert!(
            serde_json::from_value::<TrackGain>(json!({"state":"finite","linear_gain":text}))
                .is_err()
        );
    }
    assert!(
        serde_json::from_value::<TrackGain>(json!({"state":"finite","linear_gain":"0".repeat(65)}))
            .is_err()
    );
}
